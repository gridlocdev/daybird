//! The menu bar (PRD §14): the page's menus, from its command catalog, inside the platform's standard ones.

use serde_json::Value;
use tauri::menu::{
    AboutMetadata, CheckMenuItemBuilder, IsMenuItem, Menu, MenuItemBuilder, PredefinedMenuItem,
    SubmenuBuilder,
};
use tauri::{AppHandle, Wry};

/// Items the app handles itself rather than sending to the page. The page's command ids have no `:`.
pub const QUIT: &str = "app:quit";
pub const ZOOM_RESET: &str = "app:zoom-reset";
pub const ZOOM_IN: &str = "app:zoom-in";
pub const ZOOM_OUT: &str = "app:zoom-out";
pub const FULL_SCREEN: &str = "app:full-screen";
pub const MAXIMIZE: &str = "app:maximize";
pub const DEV_TOOLS: &str = "app:dev-tools";

/// The page's Settings item. On macOS it moves from File to the app menu, where Mac apps keep it.
const SETTINGS_LABEL: &str = "Settings…";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    Cut,
    Copy,
    Paste,
    SelectAll,
    About,
    Services,
    Hide,
    HideOthers,
    ShowAll,
    Minimize,
    Zoom,
    BringAllToFront,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Separator,
    Role(Role),
    Command { id: String, label: String, accelerator: Option<String>, enabled: bool, checked: Option<bool> },
    Menu { label: String, items: Vec<Item> },
}

fn own(id: &str, label: &str, accelerator: Option<&str>) -> Item {
    Item::Command {
        id: id.into(),
        label: label.into(),
        accelerator: accelerator.map(Into::into),
        enabled: true,
        checked: None,
    }
}

/// The only roles the page may ask for: the Edit menu's clipboard commands. Undo and Redo are the page's own.
fn page_role(name: &str) -> Option<Role> {
    Some(match name {
        "cut" => Role::Cut,
        "copy" => Role::Copy,
        "paste" => Role::Paste,
        "selectAll" => Role::SelectAll,
        _ => return None,
    })
}

/// The page writes accelerators with Electron's key names; two of them are called something else here.
fn accelerator(page: &str) -> String {
    match page.rsplit_once('+') {
        Some((modifiers, "Return")) => format!("{modifiers}+Enter"),
        Some((modifiers, "Plus")) => format!("{modifiers}+="),
        _ => page.into(),
    }
}

/// One item of the page's menus. Anything that isn't well formed is left out.
fn page_item(item: &Value) -> Option<Item> {
    if item["type"] == "separator" {
        return Some(Item::Separator);
    }
    if let Some(role) = item.get("role") {
        return page_role(role.as_str()?).map(Item::Role);
    }
    let label = item["label"].as_str()?.to_string();
    if let Some(items) = item.get("submenu") {
        return Some(Item::Menu { label, items: page_items(items.as_array()?) });
    }
    let id = item["command"].as_str().filter(|id| !id.contains(':'))?.to_string();
    Some(Item::Command {
        id,
        label,
        accelerator: item["accelerator"].as_str().map(accelerator),
        enabled: item["enabled"] != false,
        checked: (item["type"] == "checkbox").then(|| item["checked"] == true),
    })
}

pub fn page_items(items: &[Value]) -> Vec<Item> {
    items.iter().filter_map(page_item).collect()
}

/// Takes the Settings item out of File, with a separator it leaves dangling.
fn take_settings(items: &mut Vec<Item>) -> Option<Item> {
    let at =
        items.iter().position(|i| matches!(i, Item::Command { label, .. } if label == SETTINGS_LABEL))?;
    let settings = items.remove(at);
    while items.first() == Some(&Item::Separator) {
        items.remove(0);
    }
    while items.last() == Some(&Item::Separator) {
        items.pop();
    }
    Some(settings)
}

/// The platform's standard menus around the page's: the app menu on macOS (with Settings and Quit), Quit at the
/// end of File elsewhere, a View block with zoom and full screen, and a Window menu before Help.
pub fn with_standard_menus(mut menus: Vec<Item>, mac: bool, dev_tools: bool) -> Vec<Item> {
    use Item::{Role as R, Separator};
    let mut settings = None;
    for menu in &mut menus {
        let Item::Menu { label, items } = menu else { continue };
        match label.as_str() {
            "File" if mac => settings = take_settings(items),
            "File" if cfg!(windows) => items.extend([Separator, own(QUIT, "Exit", None)]),
            "File" => items.extend([Separator, own(QUIT, "Quit", Some("CmdOrCtrl+Q"))]),
            "View" => {
                items.extend([
                    Separator,
                    own(ZOOM_RESET, "Actual Size", Some("CmdOrCtrl+0")),
                    // ⌘= without Shift is the page's: it makes the hours taller.
                    own(ZOOM_IN, "Zoom In", Some("CmdOrCtrl+Shift+=")),
                    own(ZOOM_OUT, "Zoom Out", Some("CmdOrCtrl+-")),
                    Separator,
                    own(FULL_SCREEN, "Toggle Full Screen", Some(if mac { "Ctrl+Cmd+F" } else { "F11" })),
                ]);
                if dev_tools {
                    let keys = if mac { "Alt+Cmd+I" } else { "Ctrl+Shift+I" };
                    items.push(own(DEV_TOOLS, "Toggle Developer Tools", Some(keys)));
                }
            }
            _ => {}
        }
    }
    let zoom = if mac { R(Role::Zoom) } else { own(MAXIMIZE, "Zoom", None) };
    let mut window = vec![R(Role::Minimize), zoom];
    if mac {
        window.extend([Separator, R(Role::BringAllToFront)]);
    }
    let help = menus.iter().position(|m| matches!(m, Item::Menu { label, .. } if label == "Help"));
    menus.insert(help.unwrap_or(menus.len()), Item::Menu { label: "Window".into(), items: window });
    if mac {
        let mut app = vec![R(Role::About), Separator];
        app.extend(settings.into_iter().flat_map(|s| [s, Separator]));
        app.extend([
            R(Role::Services),
            Separator,
            R(Role::Hide),
            R(Role::HideOthers),
            R(Role::ShowAll),
            Separator,
            own(QUIT, "Quit Daybird", Some("CmdOrCtrl+Q")),
        ]);
        menus.insert(0, Item::Menu { label: "Daybird".into(), items: app });
    }
    // A menu left empty (File on macOS once Settings moves out) isn't shown.
    menus.retain(|m| !matches!(m, Item::Menu { items, .. } if items.is_empty()));
    menus
}

/// A label as the system's menus want it, where a single `&` marks the next letter as the key to press.
fn escaped(label: &str) -> String {
    label.replace('&', "&&")
}

fn build_role(app: &AppHandle, role: Role) -> tauri::Result<Box<dyn IsMenuItem<Wry>>> {
    let about = AboutMetadata {
        name: Some("Daybird".into()),
        version: Some(app.package_info().version.to_string()),
        ..Default::default()
    };
    Ok(Box::new(match role {
        Role::Cut => PredefinedMenuItem::cut(app, None)?,
        Role::Copy => PredefinedMenuItem::copy(app, None)?,
        Role::Paste => PredefinedMenuItem::paste(app, None)?,
        Role::SelectAll => PredefinedMenuItem::select_all(app, None)?,
        Role::About => PredefinedMenuItem::about(app, None, Some(about))?,
        Role::Services => PredefinedMenuItem::services(app, None)?,
        Role::Hide => PredefinedMenuItem::hide(app, None)?,
        Role::HideOthers => PredefinedMenuItem::hide_others(app, None)?,
        Role::ShowAll => PredefinedMenuItem::show_all(app, None)?,
        Role::Minimize => PredefinedMenuItem::minimize(app, None)?,
        Role::Zoom => PredefinedMenuItem::maximize(app, Some("Zoom"))?,
        Role::BringAllToFront => PredefinedMenuItem::bring_all_to_front(app, None)?,
    }))
}

fn build_item(app: &AppHandle, item: &Item) -> tauri::Result<Box<dyn IsMenuItem<Wry>>> {
    Ok(match item {
        Item::Separator => Box::new(PredefinedMenuItem::separator(app)?),
        Item::Role(role) => build_role(app, *role)?,
        Item::Command { id, label, accelerator, enabled, checked: None } => {
            let mut b = MenuItemBuilder::with_id(id, escaped(label)).enabled(*enabled);
            if let Some(keys) = accelerator {
                b = b.accelerator(keys);
            }
            Box::new(b.build(app)?)
        }
        Item::Command { id, label, accelerator, enabled, checked: Some(on) } => {
            let mut b = CheckMenuItemBuilder::with_id(id, escaped(label)).enabled(*enabled).checked(*on);
            if let Some(keys) = accelerator {
                b = b.accelerator(keys);
            }
            Box::new(b.build(app)?)
        }
        Item::Menu { label, items } => {
            let built = items.iter().map(|i| build_item(app, i)).collect::<tauri::Result<Vec<_>>>()?;
            let refs: Vec<&dyn IsMenuItem<Wry>> = built.iter().map(AsRef::as_ref).collect();
            let menu = SubmenuBuilder::new(app, escaped(label)).items(&refs).build()?;
            #[cfg(target_os = "macos")]
            match label.as_str() {
                "Window" => menu.set_as_windows_menu_for_nsapp()?,
                "Help" => menu.set_as_help_menu_for_nsapp()?,
                _ => {}
            }
            Box::new(menu)
        }
    })
}

pub fn build(app: &AppHandle, menus: &[Item]) -> tauri::Result<Menu<Wry>> {
    let built = menus.iter().map(|i| build_item(app, i)).collect::<tauri::Result<Vec<_>>>()?;
    let refs: Vec<&dyn IsMenuItem<Wry>> = built.iter().map(AsRef::as_ref).collect();
    Menu::with_items(app, &refs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn labels(item: &Item) -> Vec<String> {
        let Item::Menu { items, .. } = item else { panic!("not a menu") };
        items
            .iter()
            .map(|i| match i {
                Item::Separator => "-".into(),
                Item::Role(role) => format!("{role:?}"),
                Item::Command { label, .. } | Item::Menu { label, .. } => label.clone(),
            })
            .collect()
    }

    fn page() -> Vec<Item> {
        let menus = json!([
            { "label": "File", "submenu": [
                { "label": "New Session", "command": "file.new", "accelerator": "CmdOrCtrl+N" },
                { "type": "separator" },
                { "label": "Settings…", "command": "app.settings", "accelerator": "CmdOrCtrl+," },
            ] },
            { "label": "View", "submenu": [
                { "label": "Basic", "command": "view.basic", "type": "checkbox", "checked": true, "enabled": false },
            ] },
            { "label": "Help", "submenu": [{ "label": "Keyboard Shortcuts", "command": "help.shortcuts" }] },
        ]);
        page_items(menus.as_array().unwrap())
    }

    #[test]
    fn the_mac_menu_bar_has_the_app_menu_with_settings() {
        let menus = with_standard_menus(page(), true, false);
        let names: Vec<_> =
            menus.iter().map(|m| if let Item::Menu { label, .. } = m { label } else { "" }).collect();
        assert_eq!(names, ["Daybird", "File", "View", "Window", "Help"]);
        assert_eq!(
            labels(&menus[0]),
            [
                "About",
                "-",
                "Settings…",
                "-",
                "Services",
                "-",
                "Hide",
                "HideOthers",
                "ShowAll",
                "-",
                "Quit Daybird"
            ]
        );
        assert_eq!(labels(&menus[1]), ["New Session"]);
        assert_eq!(labels(&menus[3]), ["Minimize", "Zoom", "-", "BringAllToFront"]);
    }

    #[test]
    fn elsewhere_quit_ends_file_and_settings_stays() {
        let menus = with_standard_menus(page(), false, true);
        assert_eq!(
            labels(&menus[0]),
            ["New Session", "-", "Settings…", "-", if cfg!(windows) { "Exit" } else { "Quit" }]
        );
        assert_eq!(labels(&menus[1]).last().unwrap(), "Toggle Developer Tools");
        assert_eq!(labels(&menus[2]), ["Minimize", "Zoom"]);
    }

    #[test]
    fn a_menu_left_empty_is_not_shown() {
        let only =
            json!([{ "label": "File", "submenu": [{ "label": "Settings…", "command": "app.settings" }] }]);
        let menus = with_standard_menus(page_items(only.as_array().unwrap()), true, false);
        assert!(!menus.iter().any(|m| matches!(m, Item::Menu { label, .. } if label == "File")));
    }

    #[test]
    fn malformed_items_and_other_roles_are_left_out() {
        let odd = json!([
            null, "text", { "role": "quit" }, { "role": 4 }, { "label": 3 }, { "label": "No command" },
            { "label": "Not the page's", "command": "app:quit" }, { "label": "M", "submenu": "x" },
            { "role": "copy" },
        ]);
        assert_eq!(page_items(odd.as_array().unwrap()), [Item::Role(Role::Copy)]);
    }

    #[test]
    fn checkboxes_keep_their_state_and_key_names_are_translated() {
        let Item::Menu { items, .. } = &page()[1] else { panic!() };
        assert!(matches!(&items[0], Item::Command { enabled: false, checked: Some(true), .. }));
        assert_eq!(accelerator("CmdOrCtrl+Shift+Return"), "CmdOrCtrl+Shift+Enter");
        assert_eq!(accelerator("CmdOrCtrl+Plus"), "CmdOrCtrl+=");
        assert_eq!(accelerator("CmdOrCtrl+,"), "CmdOrCtrl+,");
    }
}
