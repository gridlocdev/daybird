//! Quitting (PRD §14): the page finishes its saves and keeps a snapshot of what it couldn't save, then the app ends.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Manager};

use crate::{Desktop, lock, tell_page, window};

/// How long quitting waits for the page to finish saving.
const WAIT: Duration = Duration::from_secs(3);
/// How long WebKit may take to put the page's last `localStorage` writes on disk (it gathers them for half a second).
/// They are lost if the app ends first: the snapshot of unsaved changes, or a setting changed just before.
const STORAGE_WAIT: Duration = Duration::from_millis(1000);

#[derive(Default)]
pub struct Quit {
    asked: AtomicBool,
    /// The system asked (the Dock's Quit, logging out, shutting down) and waits for an answer.
    #[cfg(target_os = "macos")]
    system_waits: AtomicBool,
    page_ready: Mutex<Option<Sender<()>>>,
}

impl Quit {
    /// The page has nothing left to save.
    pub fn page_is_ready(&self) {
        if let Some(sender) = self.page_ready.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let _ = sender.send(());
        }
    }
}

/// Starts quitting, once. A page that doesn't answer in time doesn't keep the app open.
pub fn start(app: &AppHandle) {
    let desktop = app.state::<Desktop>();
    if desktop.quit.asked.swap(true, Ordering::SeqCst) {
        return;
    }
    let (sender, ready) = channel();
    *lock(&desktop.quit.page_ready) = Some(sender);
    if let Some(window) = window::main(app) {
        window::remember(&window, &desktop.window);
        tell_page(app, "closeRequested()");
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = ready.recv_timeout(WAIT);
        // The user is done; only the storage isn't.
        if let Some(window) = window::main(&app) {
            let _ = window.hide();
        }
        std::thread::sleep(STORAGE_WAIT);
        let on_main = app.clone();
        if app.run_on_main_thread(move || finish(&on_main)).is_err() {
            std::process::exit(0);
        }
    });
}

fn finish(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    if app.state::<Desktop>().quit.system_waits.load(Ordering::SeqCst) {
        return macos::answer();
    }
    // The last window going ends the app.
    match window::main(app) {
        Some(window) => drop(window.destroy()),
        None => app.exit(0),
    }
}

/// Makes the system's own ways to quit wait for the page too.
#[cfg(target_os = "macos")]
pub use macos::listen;

#[cfg(target_os = "macos")]
mod macos {
    use super::{AppHandle, Desktop, Manager, Ordering};
    use objc2::ffi::class_addMethod;
    use objc2::runtime::{AnyObject, Imp, NSObjectProtocol, Sel};
    use objc2::{MainThreadMarker, sel};
    use objc2_app_kit::{NSApplication, NSApplicationTerminateReply};
    use std::sync::OnceLock;

    static APP: OnceLock<AppHandle> = OnceLock::new();

    extern "C-unwind" fn should_terminate(
        _delegate: *mut AnyObject,
        _cmd: Sel,
        _sender: *mut AnyObject,
    ) -> NSApplicationTerminateReply {
        let Some(app) = APP.get() else { return NSApplicationTerminateReply::TerminateNow };
        app.state::<Desktop>().quit.system_waits.store(true, Ordering::SeqCst);
        super::start(app);
        NSApplicationTerminateReply::TerminateLater
    }

    /// The window library's app delegate doesn't answer `applicationShouldTerminate:`, which ends the app at once,
    /// so this gives it an answer.
    pub fn listen(app: &AppHandle) {
        let Some(main) = MainThreadMarker::new() else { return };
        let ns_app = NSApplication::sharedApplication(main);
        let Some(delegate) = ns_app.delegate() else { return };
        let selector = sel!(applicationShouldTerminate:);
        if delegate.respondsToSelector(selector) || APP.set(app.clone()).is_err() {
            return;
        }
        let object: &AnyObject = (*delegate).as_ref();
        // SAFETY: the function has the method's signature, which the type string spells out (an NSUInteger from self,
        // the selector and an object), and it lives as long as the program.
        unsafe {
            let method = std::mem::transmute::<
                extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> NSApplicationTerminateReply,
                Imp,
            >(should_terminate);
            let class = std::ptr::from_ref(object.class()).cast_mut();
            class_addMethod(class, selector, method, c"Q@:@".as_ptr());
        }
        // Set again, so the system looks for the method.
        ns_app.setDelegate(Some(&delegate));
    }

    /// Lets the quit the system asked for go on.
    pub fn answer() {
        if let Some(main) = MainThreadMarker::new() {
            NSApplication::sharedApplication(main).replyToApplicationShouldTerminate(true);
        }
    }
}
