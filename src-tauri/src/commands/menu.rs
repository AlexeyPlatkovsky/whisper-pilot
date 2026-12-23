//! The app's own items in the macOS menu bar. They join the standard menu,
//! because it carries Copy, Paste, Hide and Quit with their shortcuts. The main
//! window does the work: only it knows what is possible right now.

use super::bubble::restore_main_from_bubble;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager};

const NEW: &str = "new";
const OPEN: &str = "open";
const SETTINGS: &str = "settings";
const FIND: &str = "find";

pub(crate) fn setup(app: &AppHandle) -> tauri::Result<()> {
    let menu = Menu::default(app)?;
    let item = |id, label, shortcut| MenuItem::with_id(app, id, label, true, Some(shortcut));
    if let Some(app_menu) = submenu(&menu, |_, position| position == 0)? {
        // Below "About", where macOS apps have it.
        let position = 2.min(app_menu.items()?.len());
        let separator = PredefinedMenuItem::separator(app)?;
        let settings = item(SETTINGS, "Settings…", "Cmd+,")?;
        app_menu.insert_items(&[&settings, &separator], position)?;
    }
    if let Some(file) = submenu(&menu, |title, _| title == "File")? {
        let separator = PredefinedMenuItem::separator(app)?;
        let new = item(NEW, "New", "Cmd+N")?;
        let open = item(OPEN, "Open Audio or Video…", "Cmd+O")?;
        file.insert_items(&[&new, &open, &separator], 0)?;
    }
    if let Some(edit) = submenu(&menu, |title, _| title == "Edit")? {
        let separator = PredefinedMenuItem::separator(app)?;
        edit.append_items(&[&separator, &item(FIND, "Find in Transcript…", "Cmd+F")?])?;
    }
    app.set_menu(menu)?;
    app.on_menu_event(|app, event| {
        let command = event.id().as_ref();
        if [NEW, OPEN, SETTINGS, FIND].contains(&command) {
            send_to_main(app, command);
        }
    });
    Ok(())
}

fn submenu(
    menu: &Menu<tauri::Wry>,
    is_wanted: impl Fn(&str, usize) -> bool,
) -> tauri::Result<Option<Submenu<tauri::Wry>>> {
    for (position, entry) in menu.items()?.iter().enumerate() {
        if let Some(submenu) = entry.as_submenu() {
            if is_wanted(&submenu.text()?, position) {
                return Ok(Some(submenu.clone()));
            }
        }
    }
    Ok(None)
}

fn send_to_main(app: &AppHandle, command: &str) {
    let is_hidden = app
        .get_webview_window("main")
        .is_some_and(|main| !main.is_visible().unwrap_or(true));
    if is_hidden {
        if let Err(error) = restore_main_from_bubble(app.clone()) {
            log::error!("The menu could not show the main window: {error}");
        }
    }
    let _ = app.emit_to("main", "menu_command", command);
}
