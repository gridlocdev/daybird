//! Daybird desktop (PRD §14): one window running the web build. The page reaches this side only through
//! `daybirdNative` (bridge.js), which calls the commands below.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod calendar_folder;
#[cfg(debug_assertions)]
mod checks;
mod electron_import;
mod files;
mod menu;
mod notifications;
mod opened_files;
mod paths;
mod quit;
#[cfg(test)]
mod testing;
mod wake;
mod window;
mod window_state;

use serde::Serialize;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager, RunEvent, State, WebviewWindow, WindowEvent};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};

use calendar_folder::{Folders, WriteOptions};
use notifications::Reminder;
use opened_files::OpenedFiles;
use paths::DataPaths;

/// Native UI a headless run would have shown, for the checks to read instead.
#[derive(Default, Serialize)]
pub struct HeadlessLog {
    /// Dialogs that would have been shown.
    pub dialogs: Vec<String>,
    pub notifications: Vec<Reminder>,
    /// How often the window would have come forward.
    pub shown: u32,
    /// The files the next dialogs are answered with; without one, a dialog is cancelled.
    #[serde(skip)]
    pub answers: Vec<PathBuf>,
}

pub struct Desktop {
    pub headless: bool,
    paths: DataPaths,
    folders: Folders,
    pub log: Mutex<HeadlessLog>,
    pub window: window::WindowMemory,
    quit: quit::Quit,
    wake: wake::Wake,
}

/// A lock that another thread's panic doesn't poison for good.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Desktop {
    fn default_parent(&self, app: &AppHandle) -> tauri::Result<paths::DefaultParent> {
        let home = app.path().home_dir()?;
        let documents = app.path().document_dir().unwrap_or_else(|_| home.join("Documents"));
        Ok(paths::default_parent(cfg!(target_os = "macos"), &home, &documents, &self.paths, |p| p.exists()))
    }

    /// Asks the user for a file or folder; None when they cancel. A headless run shows nothing: it notes `title` and
    /// gives the answer the check left.
    fn ask(
        &self,
        window: &WebviewWindow,
        title: &str,
        show: impl FnOnce(FileDialogBuilder<tauri::Wry>) -> Option<FilePath>,
    ) -> Result<Option<PathBuf>, String> {
        if self.headless {
            let mut log = lock(&self.log);
            log.dialogs.push(title.into());
            return Ok(if log.answers.is_empty() { None } else { Some(log.answers.remove(0)) });
        }
        let picked = show(window.dialog().file().set_parent(window).set_title(title));
        picked.map(|p| p.into_path().map_err(|e| e.to_string())).transpose()
    }
}

/// Calls one of the page's listeners (`__daybirdHost` in bridge.js). It only fails when the window is going away.
pub fn tell_page(app: &AppHandle, call: &str) {
    let Some(window) = window::main(app) else { return };
    if let Err(e) = window.eval(format!("globalThis.__daybirdHost?.{call}")) {
        eprintln!("Could not reach the page: {e}");
    }
}

#[tauri::command(async)]
fn folder_current(desktop: State<Desktop>) -> Value {
    desktop.folders.current()
}

#[tauri::command(async)]
fn folder_use_default(app: AppHandle, desktop: State<Desktop>) -> Result<Value, String> {
    let parent = desktop.default_parent(&app).map_err(|e| e.to_string())?;
    desktop.folders.open(parent.path.join("Daybird")).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn folder_choose(window: WebviewWindow, desktop: State<Desktop>) -> Result<Value, String> {
    let picked = desktop.ask(&window, "Open Calendar Folder", |dialog| {
        dialog.set_can_create_directories(true).blocking_pick_folder()
    })?;
    picked.map_or(Ok(Value::Null), |folder| desktop.folders.open(folder).map_err(|e| e.to_string()))
}

/// `list`, `move` or `remove` in the calendar folder.
#[tauri::command(async)]
fn file(desktop: State<Desktop>, op: String, args: Vec<Value>) -> Value {
    desktop.folders.call(&op, &args)
}

/// A file's bytes as they are, after a line of JSON: their version, or why there are none.
#[tauri::command(async)]
fn read_file(desktop: State<Desktop>, path: String) -> Response {
    let (head, bytes) = match desktop.folders.with(|folder| folder.read(&path)) {
        Ok((bytes, version)) => (json!({ "ok": true, "version": version }), bytes),
        Err(e) => (e.reply(), Vec::new()),
    };
    let mut reply = head.to_string().into_bytes();
    reply.push(b'\n');
    reply.extend(bytes);
    Response::new(reply)
}

/// Takes apart a call that carries a file: a line of JSON with the arguments, then the file's bytes.
fn arguments_and_bytes(request: &Request) -> Result<(Value, Vec<u8>), String> {
    let mut bytes = match request.body() {
        InvokeBody::Raw(bytes) => bytes.clone(),
        // Some web views can only send JSON, which has the bytes as numbers.
        InvokeBody::Json(list) => serde_json::from_value(list.clone()).map_err(|e| e.to_string())?,
    };
    let end = bytes.iter().position(|&b| b == b'\n').ok_or("No arguments.")?;
    let args = serde_json::from_slice(&bytes[..end]).map_err(|e| e.to_string())?;
    Ok((args, bytes.split_off(end + 1)))
}

#[tauri::command(async)]
fn write_file(desktop: State<Desktop>, request: Request<'_>) -> Result<Value, String> {
    let (args, bytes) = arguments_and_bytes(&request)?;
    let path = args[0].as_str().ok_or("A file name was expected.")?;
    let options = WriteOptions::from_page(&args[1]);
    Ok(match desktop.folders.with(|folder| folder.write(path, &bytes, &options)) {
        Ok(version) => json!({ "ok": true, "value": version }),
        Err(e) => e.reply(),
    })
}

/// Asks for a calendar file to import, and reads it; null when the user cancels.
#[tauri::command(async)]
fn pick_import(window: WebviewWindow, desktop: State<Desktop>) -> Result<Option<Value>, String> {
    let picked = desktop.ask(&window, "Import", |dialog| {
        dialog.add_filter("iCalendar file", &["ics"]).blocking_pick_file()
    })?;
    Ok(picked.map(|file| opened_files::read_opened(&file, None)))
}

/// Asks where to save a file the page made, and saves it; false when the user cancels.
#[tauri::command(async)]
fn save_copy(window: WebviewWindow, desktop: State<Desktop>, request: Request<'_>) -> Result<bool, String> {
    let (args, bytes) = arguments_and_bytes(&request)?;
    let name = args[0].as_str().ok_or("A file name was expected.")?;
    let downloads = window.path().download_dir();
    let picked = desktop.ask(&window, "Export", |dialog| {
        let dialog = dialog.set_file_name(name).set_can_create_directories(true);
        downloads.into_iter().fold(dialog, |d, folder| d.set_directory(folder)).blocking_save_file()
    })?;
    let Some(file) = picked else { return Ok(false) };
    files::write_atomic(&file, &bytes).map_err(|e| e.to_string())?;
    Ok(true)
}

#[tauri::command]
fn set_menu(app: AppHandle, items: Vec<Value>) -> Result<(), String> {
    show_menu(&app, menu::page_items(&items)).map_err(|e| e.to_string())
}

fn show_menu(app: &AppHandle, page: Vec<menu::Item>) -> tauri::Result<()> {
    let menus = menu::with_standard_menus(page, cfg!(target_os = "macos"), cfg!(debug_assertions));
    // A bad accelerator, say, leaves the menu bar there is.
    app.set_menu(menu::build(app, &menus)?)?;
    Ok(())
}

#[tauri::command]
fn notify(app: AppHandle, reminder: Reminder) {
    notifications::show(&app, reminder);
}

/// Calls the page's `onWake` at `time`, in milliseconds since 1970.
#[tauri::command]
fn wake_at(desktop: State<Desktop>, time: f64) {
    desktop.wake.at(time);
}

/// The files opened from outside the app that wait for the page, each read once.
#[tauri::command(async)]
fn take_opened_files(opened: State<OpenedFiles>) -> Vec<Value> {
    opened.take()
}

#[tauri::command]
fn close_ready(desktop: State<Desktop>) {
    desktop.quit.page_is_ready();
}

#[tauri::command]
fn drag_window(window: WebviewWindow, desktop: State<Desktop>) -> Result<(), String> {
    if desktop.headless { Ok(()) } else { window.start_dragging().map_err(|e| e.to_string()) }
}

#[tauri::command]
fn title_bar_double_click(window: WebviewWindow) -> Result<(), String> {
    window::toggle_maximized(&window).map_err(|e| e.to_string())
}

/// A reminder's notification was clicked: the window comes forward and the page shows the event.
pub fn notification_clicked(app: &AppHandle, id: &str) {
    window::bring_forward(app);
    tell_page(app, &format!("notificationClick({})", json!(id)));
}

/// Files were opened from outside: the page takes them once it has a calendar folder open.
fn files_opened(app: &AppHandle, files: Vec<PathBuf>) {
    // A launch by opening a file hears about it before there's a window; the page asks when it starts.
    if app.state::<OpenedFiles>().add(files) && app.try_state::<Desktop>().is_some() {
        window::bring_forward(app);
        tell_page(app, "filesOpened()");
    }
}

/// A menu item was chosen: the app's own, or a command for the page.
pub fn run_menu_item(app: &AppHandle, id: &str) {
    let Some(window) = window::main(app) else { return };
    let desktop = app.state::<Desktop>();
    let done = match id {
        menu::QUIT => {
            quit::start(app);
            Ok(())
        }
        menu::ZOOM_RESET => window::zoom(&window, &desktop.window, |_| 1.0),
        menu::ZOOM_IN => window::zoom(&window, &desktop.window, |z| z * window::ZOOM_STEP),
        menu::ZOOM_OUT => window::zoom(&window, &desktop.window, |z| z / window::ZOOM_STEP),
        menu::FULL_SCREEN => window.is_fullscreen().and_then(|on| window.set_fullscreen(!on)),
        menu::MAXIMIZE => window::toggle_maximized(&window),
        #[cfg(debug_assertions)]
        menu::DEV_TOOLS => {
            if window.is_devtools_open() {
                window.close_devtools();
            } else {
                window.open_devtools();
            }
            Ok(())
        }
        id => {
            tell_page(app, &format!("command({})", json!(id)));
            Ok(())
        }
    };
    if let Err(e) = done {
        eprintln!("{id} failed: {e}");
    }
}

fn on_window_event(window: &WebviewWindow, event: &WindowEvent) {
    let app = window.app_handle();
    let desktop = window.state::<Desktop>();
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            window::remember(window, &desktop.window);
            // A Mac app keeps running with its window closed. Hiding it keeps the page, so reminders still ring.
            if cfg!(target_os = "macos") {
                if let Err(e) = window.hide() {
                    eprintln!("Could not close the window: {e}");
                }
            } else {
                quit::start(app);
            }
        }
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            // Full screen hides the traffic lights, so the page drops the room it keeps for them.
            if let Some(on) = window::full_screen_changed(window, &desktop.window) {
                tell_page(app, &format!("fullScreen({on})"));
            }
            window::note(&desktop.window);
        }
        _ => {}
    }
}

/// Text fields underline misspelled words and change nothing by themselves, as in a browser. The web view would
/// otherwise follow the system's keyboard settings: no underlines, but straight quotes and words changed while typing.
/// These are defaults for this run, so a choice made in the Edit or right-click menu still wins.
#[cfg(target_os = "macos")]
fn spell_as_a_browser_does() {
    use objc2_foundation::{NSDictionary, NSNumber, NSString, NSUserDefaults, ns_string};

    let on = [ns_string!("WebContinuousSpellCheckingEnabled")];
    let off = [
        ns_string!("WebAutomaticSpellingCorrectionEnabled"),
        ns_string!("WebAutomaticQuoteSubstitutionEnabled"),
        ns_string!("WebAutomaticDashSubstitutionEnabled"),
        ns_string!("WebAutomaticTextReplacementEnabled"),
    ];
    let names: Vec<&NSString> = on.iter().chain(&off).copied().collect();
    let values: Vec<_> = names.iter().map(|name| NSNumber::new_bool(on.contains(name))).collect();
    let defaults = NSDictionary::from_retained_objects(&names, &values);
    // SAFETY: every value is a number, which a defaults domain may hold.
    unsafe {
        let _: () = objc2::msg_send![&*NSUserDefaults::standardUserDefaults(), registerDefaults: &*defaults];
    }
}

fn main() {
    let env = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect::<paths::Env>();
    let headless = paths::is_headless(&env);
    let mut context = tauri::generate_context!();
    // One running copy per profile: a second start hands its files to the first (below). A check, with a profile of
    // its own, never meets the owner's copy.
    if headless || env.contains_key("DAYBIRD_USER_DATA") {
        let profile = env.get("DAYBIRD_USER_DATA").cloned().unwrap_or_else(|| std::process::id().to_string());
        let check = &files::version_of(profile.as_bytes())[..12];
        context.config_mut().identifier = format!("{}.check-{check}", context.config().identifier);
    }
    let opened = OpenedFiles::default();
    let args: Vec<String> = std::env::args_os().skip(1).filter_map(|a| a.into_string().ok()).collect();
    opened.add(opened_files::ics_arguments(&args, &std::env::current_dir().unwrap_or_default()));

    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.on_web_content_process_terminate(window::load_again);
    builder
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            window::bring_forward(app);
            files_opened(app, opened_files::ics_arguments(args.get(1..).unwrap_or_default(), cwd.as_ref()));
        }))
        .plugin(tauri_plugin_dialog::init())
        // The app builds its own menu bar; until the page sends its part, it has only the standard one.
        .enable_macos_default_menu(false)
        .manage(opened)
        .invoke_handler(tauri::generate_handler![
            folder_current,
            folder_use_default,
            folder_choose,
            file,
            read_file,
            write_file,
            pick_import,
            save_copy,
            set_menu,
            notify,
            wake_at,
            take_opened_files,
            close_ready,
            drag_window,
            title_bar_double_click,
        ])
        .on_menu_event(|app, event| run_menu_item(app, event.id().as_ref()))
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            {
                if headless {
                    app.set_activation_policy(tauri::ActivationPolicy::Prohibited);
                }
                quit::listen(app.handle());
                spell_as_a_browser_does();
            }
            let paths = paths::data_paths(&env, headless, &app.path().config_dir()?, || {
                let temp = std::env::temp_dir();
                paths::remove_stale_profiles(&temp, SystemTime::now());
                temp.join(format!("{}{}", paths::HEADLESS_PREFIX, std::process::id()))
            });
            std::fs::create_dir_all(&paths.data)?;
            let imported = electron_import::old_storage(&paths.data);
            app.manage(Desktop {
                headless,
                window: window::WindowMemory::load(paths.data.join("window-state.json"), headless),
                folders: Folders::start(paths.data.join("folder.json"), paths.folder.clone())?,
                paths,
                log: Mutex::default(),
                quit: quit::Quit::default(),
                wake: wake::Wake::start(app.handle().clone()),
            });
            notifications::listen(app.handle());
            show_menu(app.handle(), Vec::new())?;
            let window = window::create(app.handle(), &imported)?;
            let for_events = window.clone();
            window.on_window_event(move |event| on_window_event(&for_events, event));
            Ok(())
        })
        .build(context)
        .expect("Daybird could not start")
        .run(on_run_event);
}

/// Files opened from the Finder, and the Dock icon clicked while the window is closed. Other systems pass files on
/// the command line (the single-instance plugin above) and have no Dock.
#[cfg(target_os = "macos")]
fn on_run_event(app: &AppHandle, event: RunEvent) {
    match event {
        RunEvent::Opened { urls } => {
            files_opened(app, urls.iter().filter_map(|u| u.to_file_path().ok()).collect());
        }
        RunEvent::Reopen { .. } => window::bring_forward(app),
        _ => {}
    }
}

#[cfg(not(target_os = "macos"))]
fn on_run_event(_app: &AppHandle, _event: RunEvent) {}

#[cfg(all(test, target_os = "macos"))]
mod typing_tests {
    use super::*;
    use objc2_foundation::{NSUserDefaults, ns_string};

    #[test]
    fn nothing_typed_is_changed_by_the_system() {
        spell_as_a_browser_does();
        let defaults = NSUserDefaults::standardUserDefaults();
        assert!(defaults.boolForKey(ns_string!("WebContinuousSpellCheckingEnabled")));
        // Registered, not merely absent: without a value the web view follows the system's keyboard settings.
        for name in [
            ns_string!("WebAutomaticSpellingCorrectionEnabled"),
            ns_string!("WebAutomaticQuoteSubstitutionEnabled"),
            ns_string!("WebAutomaticDashSubstitutionEnabled"),
            ns_string!("WebAutomaticTextReplacementEnabled"),
        ] {
            assert!(defaults.objectForKey(name).is_some(), "{name} has no value");
            assert!(!defaults.boolForKey(name), "{name} is on");
        }
    }
}
