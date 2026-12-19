//! Settings: save, then apply side effects immediately (widget layer/lock/visibility,
//! autostart registration, global shortcuts), then broadcast "settings".
use slate_core::models::{Settings, ShortcutAction, ShortcutStatus};
use tauri::{AppHandle, Manager, State};

use crate::events::{self, SCOPE_SETTINGS};
use crate::state::{lock, payload, AppState, CmdResult};
use crate::{autostart, platform, tray, windows as win};

#[tauri::command(async)]
pub fn get_settings(state: State<'_, AppState>) -> CmdResult<Settings> {
    state.read(|s| Ok(s.settings().clone()))
}

#[tauri::command(async)]
pub fn update_settings(app: AppHandle, mut settings: Settings) -> CmdResult<Settings> {
    let state = app.state::<AppState>();
    let old = state.settings();
    if old.widget.visible && !settings.widget.visible {
        win::hide_guard(&app)?;
    }
    let saved = state.write(|s| {
        // Owned by the store (save_widget_note); a window's older copy must not clear it.
        settings.widget.note_id = s.settings().widget.note_id;
        s.save_settings(settings)
    })?;
    let autostart_error = apply(&app, Some(&old), &saved);
    events::changed(&app, &[SCOPE_SETTINGS]);
    if let Some(msg) = autostart_error {
        // Keep the stored value truthful: it must reflect the OS registration.
        let reverted = state.write(|s| {
            let mut st = s.settings().clone();
            st.general.launch_on_startup = old.general.launch_on_startup;
            s.save_settings(st)
        });
        if reverted.is_ok() {
            events::changed(&app, &[SCOPE_SETTINGS]);
        }
        log::warn!("{msg}");
        return Err(payload("autostart", msg));
    }
    Ok(saved)
}

/// True when `old` is None (apply everything) or the projected value differs.
fn changed<T: PartialEq>(
    old: Option<&Settings>,
    new: &Settings,
    f: impl Fn(&Settings) -> T,
) -> bool {
    match old {
        None => true,
        Some(o) => f(o) != f(new),
    }
}

/// Apply the differences between `old` and `new`; with `old == None` (after a restore)
/// everything is applied. Returns an autostart error, if any (all other failures are logged
/// and reported through their own status APIs).
pub fn apply(app: &AppHandle, old: Option<&Settings>, new: &Settings) -> Option<String> {
    let state = app.state::<AppState>();
    let visible_now = old.map_or_else(|| win::widget_visible(app), |o| o.widget.visible);
    if visible_now != new.widget.visible {
        let r = if new.widget.visible {
            win::show_widget(app, false, false)
        } else {
            win::hide_widget(app, false)
        };
        if let Err(e) = r {
            log::warn!("widget visibility change failed: {}", e.code);
        }
    }
    if let Some(w) = app.get_webview_window(win::WIDGET) {
        if changed(old, new, |s| s.widget.desktop_mode) {
            let outcome =
                platform::apply_widget_layer(app, &w, new.widget.desktop_mode, &state.session);
            *lock(&state.layer) = outcome;
            log::info!("widget layer now {}", outcome.as_str());
        }
        if changed(old, new, |s| s.widget.locked) {
            win::set_widget_locked(app, new.widget.locked);
        }
    }
    if changed(old, new, |s| s.widget.desktop_mode) {
        win::notes::apply_layer_all(app, new.widget.desktop_mode);
    }
    tray::sync_lock(app, new.widget.locked);
    state.shortcuts.sync(app, &new.shortcuts);
    state.scheduler.wake();
    if changed(old, new, |s| s.general.launch_on_startup) {
        if let Err(msg) = autostart::sync(app, new.general.launch_on_startup) {
            return Some(msg);
        }
    }
    None
}

#[tauri::command(async)]
pub fn shortcut_status(state: State<'_, AppState>) -> CmdResult<Vec<ShortcutStatus>> {
    let settings = state.settings();
    Ok(state
        .shortcuts
        .statuses(&state.session, &settings.shortcuts))
}

#[tauri::command(async)]
pub fn test_shortcut(
    app: AppHandle,
    action: ShortcutAction,
    accelerator: String,
) -> CmdResult<ShortcutStatus> {
    let state = app.state::<AppState>();
    if accelerator.len() > 64 {
        return Err(crate::state::invalid("shortcut too long"));
    }
    Ok(state
        .shortcuts
        .test(&app, &state.session, action, &accelerator))
}
