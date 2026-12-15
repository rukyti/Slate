//! System tray icon and menu.
//!
//! Left click opens/focuses the master window (Windows; on Linux the StatusNotifier host
//! decides, KDE and most hosts open the menu). If the tray cannot be created or no
//! StatusNotifier host is present on Linux, `tray_available` stays false and the widget can
//! never be hidden into nothing (see `windows::hide_guard`).
use std::sync::atomic::Ordering;

use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::events::{self, SCOPE_SETTINGS};
use crate::state::{lock, AppState};
use crate::windows::{self as win, defer};

const TRAY_ICON: &[u8] = include_bytes!("../../icons/tray.png");

const ID_ADD: &str = "add";
const ID_OPEN: &str = "open";
const ID_NEW_NOTE: &str = "new_note";
const ID_SHOW_NOTES: &str = "show_notes";
const ID_SHOW: &str = "show_widget";
const ID_HIDE: &str = "hide_widget";
const ID_LOCK: &str = "lock";
const ID_PROGRESS: &str = "progress";
const ID_SETTINGS: &str = "settings";
const ID_EXIT: &str = "exit";

pub struct TrayHandles {
    _tray: TrayIcon<Wry>,
    progress: MenuItem<Wry>,
    lock: CheckMenuItem<Wry>,
}

/// Create the tray. Returns whether a tray is actually visible to the user.
pub fn create(app: &AppHandle) -> bool {
    // On Linux the tray backend dlopen()s libayatana-appindicator (optional on Arch) and
    // panics if it is missing; with panic=abort that would kill the app. Check first.
    #[cfg(target_os = "linux")]
    if !crate::platform::linux::appindicator_library_present() {
        log::warn!("libayatana-appindicator/libappindicator not found; running without a tray");
        return false;
    }
    match build(app) {
        Ok(handles) => {
            *lock(&app.state::<AppState>().tray) = Some(handles);
            #[cfg(target_os = "linux")]
            let visible = crate::platform::linux::status_notifier_available();
            #[cfg(not(target_os = "linux"))]
            let visible = true;
            if !visible {
                log::warn!("tray icon created but no StatusNotifier host is running; treating tray as unavailable");
            }
            app.state::<AppState>()
                .tray_available
                .store(visible, Ordering::SeqCst);
            refresh(app);
            visible
        }
        Err(e) => {
            log::warn!("system tray unavailable: {e}");
            false
        }
    }
}

fn build(app: &AppHandle) -> tauri::Result<TrayHandles> {
    let settings = app.state::<AppState>().settings();
    let add = MenuItem::with_id(app, ID_ADD, "Add task", true, None::<&str>)?;
    let open = MenuItem::with_id(app, ID_OPEN, "Open Slate", true, None::<&str>)?;
    let new_note = MenuItem::with_id(app, ID_NEW_NOTE, "New note", true, None::<&str>)?;
    let show_notes = MenuItem::with_id(app, ID_SHOW_NOTES, "Show all notes", true, None::<&str>)?;
    let show = MenuItem::with_id(app, ID_SHOW, "Show widget", true, None::<&str>)?;
    let hide = MenuItem::with_id(app, ID_HIDE, "Hide widget", true, None::<&str>)?;
    let lock_item = CheckMenuItem::with_id(
        app,
        ID_LOCK,
        "Lock widget position",
        true,
        settings.widget.locked,
        None::<&str>,
    )?;
    let progress = MenuItem::with_id(app, ID_PROGRESS, "Today: loading", false, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, ID_SETTINGS, "Settings", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, ID_EXIT, "Exit", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let sep3 = PredefinedMenuItem::separator(app)?;
    let sep_notes = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[
            &add,
            &open,
            &sep_notes,
            &new_note,
            &show_notes,
            &sep1,
            &show,
            &hide,
            &lock_item,
            &sep2,
            &progress,
            &settings_item,
            &sep3,
            &exit,
        ],
    )?;
    let tray = TrayIconBuilder::with_id("slate")
        .icon(Image::from_bytes(TRAY_ICON)?)
        .tooltip("Slate")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(on_menu)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                defer(tray.app_handle(), |app| {
                    use slate_core::models::TrayClick;
                    let action = app.state::<AppState>().settings().general.tray_click;
                    let res = match action {
                        TrayClick::Dashboard => win::open_master(app, None),
                        TrayClick::Widget => win::show_widget(app, true, true),
                        TrayClick::QuickAdd => win::open_quick_add(app),
                    };
                    if let Err(e) = res {
                        log::warn!("tray click action failed: {}", e.code);
                    }
                });
            }
        })
        .build(app)?;
    Ok(TrayHandles {
        _tray: tray,
        progress,
        lock: lock_item,
    })
}

fn on_menu(app: &AppHandle, event: MenuEvent) {
    let id = event.id().as_ref().to_string();
    defer(app, move |app| {
        let result = match id.as_str() {
            ID_ADD => win::open_quick_add(app),
            ID_OPEN => win::open_master(app, None),
            ID_NEW_NOTE => win::notes::create_note(app, None, true, None).map(|_| ()),
            ID_SHOW_NOTES => win::notes::show_all_notes(app),
            ID_SHOW => win::show_widget(app, true, true),
            ID_HIDE => win::hide_widget(app, true),
            ID_SETTINGS => win::open_master(app, Some("settings")),
            ID_LOCK => toggle_lock(app),
            ID_EXIT => {
                crate::exit(app);
                Ok(())
            }
            _ => Ok(()),
        };
        if let Err(e) = result {
            log::warn!("tray action {id} failed: {}", e.code);
        }
    });
}

fn toggle_lock(app: &AppHandle) -> crate::state::CmdResult<()> {
    let state = app.state::<AppState>();
    let locked = state.write(|s| {
        let mut st = s.settings().clone();
        st.widget.locked = !st.widget.locked;
        s.save_settings(st).map(|st| st.widget.locked)
    })?;
    win::set_widget_locked(app, locked);
    sync_lock(app, locked);
    events::changed(app, &[SCOPE_SETTINGS]);
    Ok(())
}

/// Keep the check item in step with the setting (changed from the widget or settings).
pub fn sync_lock(app: &AppHandle, locked: bool) {
    let item = lock(&app.state::<AppState>().tray)
        .as_ref()
        .map(|t| t.lock.clone());
    if let Some(item) = item {
        if let Err(e) = item.set_checked(locked) {
            log::debug!("tray lock item: {e}");
        }
    }
}

/// Text of the progress line. Pure for testing.
pub fn progress_text(p: Option<(u32, u32)>) -> String {
    match p {
        None => "Today: database unavailable".into(),
        Some((_, 0)) => "Today: nothing scheduled".into(),
        Some((done, total)) if done >= total => format!("Today: all {total} done"),
        Some((done, total)) => format!("Today: {done} of {total} done"),
    }
}

/// Update the "Today's progress" line. Called after every broadcast change.
pub fn refresh(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let item = lock(&state.tray).as_ref().map(|t| t.progress.clone());
    let Some(item) = item else { return };
    let progress = if state.has_store() {
        state
            .read(|s| s.today_progress())
            .ok()
            .map(|p| (p.completed, p.total))
    } else {
        None
    };
    if let Err(e) = item.set_text(progress_text(progress)) {
        log::debug!("tray progress item: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::progress_text;

    #[test]
    fn progress_line() {
        assert_eq!(progress_text(Some((3, 5))), "Today: 3 of 5 done");
        assert_eq!(progress_text(Some((5, 5))), "Today: all 5 done");
        assert_eq!(progress_text(Some((0, 0))), "Today: nothing scheduled");
        assert_eq!(progress_text(None), "Today: database unavailable");
    }
}
