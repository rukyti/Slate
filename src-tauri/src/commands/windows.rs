//! Window commands. Window creation must not happen in synchronous commands on Windows
//! (WebView2 deadlock), so these are async and run off the main thread.
use slate_core::models::{AppInfo, ErrorPayloadRef, PlatformInfo};
use tauri::{AppHandle, Manager, State};

use crate::state::{lock, AppState, CmdResult};
use crate::windows as win;

#[tauri::command(async)]
pub fn open_master(app: AppHandle, view: Option<String>) -> CmdResult<()> {
    win::open_master(&app, view.as_deref())
}

#[tauri::command(async)]
pub fn open_quick_add(app: AppHandle) -> CmdResult<()> {
    win::open_quick_add(&app)
}

#[tauri::command(async)]
pub fn close_quick_add(app: AppHandle) -> CmdResult<()> {
    win::close_quick_add(&app)
}

#[tauri::command(async)]
pub fn set_widget_visible(app: AppHandle, visible: bool) -> CmdResult<()> {
    if visible {
        // Toggled from the dashboard's settings: keep focus there.
        win::show_widget(&app, true, false)
    } else {
        win::hide_widget(&app, true)
    }
}

#[tauri::command(async)]
pub fn reset_widget_position(app: AppHandle) -> CmdResult<()> {
    win::reset_widget_position(&app)
}

#[tauri::command(async)]
pub fn exit_app(app: AppHandle) -> CmdResult<()> {
    crate::exit(&app);
    Ok(())
}

/// An uncaught error from a window's script, so a frozen or blank window leaves a trace in the
/// log. Only the message and where it happened are sent, capped in length.
#[tauri::command]
pub fn log_frontend_error(window: tauri::WebviewWindow, message: String) {
    log::error!("[{}] {}", window.label(), one_line(&message));
}

/// Capped, with control characters (newlines) replaced so one error is one log line.
fn one_line(message: &str) -> String {
    message
        .chars()
        .take(400)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

#[tauri::command(async)]
pub fn app_info(app: AppHandle, state: State<'_, AppState>) -> CmdResult<AppInfo> {
    let p = &state.paths;
    Ok(AppInfo {
        version: app.package_info().version.to_string(),
        build_profile: if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
        .into(),
        target: crate::target_triple(),
        data_dir: p.data_dir.to_string_lossy().into_owned(),
        backup_dir: p.backup_dir.to_string_lossy().into_owned(),
        db_path: p.db_path.to_string_lossy().into_owned(),
        schema_version: state.schema_version(),
        db_error: state.db_error().map(|e| ErrorPayloadRef {
            code: e.code,
            message: e.message,
        }),
    })
}

#[tauri::command(async)]
pub fn platform_info(state: State<'_, AppState>) -> CmdResult<PlatformInfo> {
    let layer = *lock(&state.layer);
    let tray = state.tray_available();
    Ok(PlatformInfo {
        os: std::env::consts::OS.into(),
        session_type: state.session.session_type.clone(),
        desktop_environment: state.session.desktop.clone(),
        tray_available: tray,
        global_shortcuts_supported: state
            .session
            .global_shortcuts_unsupported_reason()
            .is_none(),
        widget_layer_effective: layer.as_str().into(),
        notes: crate::platform::notes(&state.session, layer, tray),
    })
}

/// Two-state switching: open the dashboard (master window) and put the sticky widget away.
/// The widget is hidden without persisting, so closing the dashboard brings it back.
#[tauri::command(async)]
pub fn switch_to_dashboard(app: AppHandle, view: Option<String>) -> CmdResult<()> {
    win::open_master(&app, view.as_deref())?;
    win::hide_widget(&app, false)
}

/// Two-state switching: show the sticky widget and close the dashboard.
#[tauri::command(async)]
pub fn switch_to_sticky(app: AppHandle) -> CmdResult<()> {
    win::show_widget(&app, true, true)?;
    if let Some(w) = app.get_webview_window(win::MASTER) {
        w.destroy()
            .map_err(|e| crate::state::invalid(e.to_string()))?;
    }
    Ok(())
}

/// Minimise the sticky widget to its taskbar button (title-bar key). Desktop mode normally
/// undoes system minimises (Show desktop), so this one is marked as user-requested first.
#[tauri::command(async)]
pub fn minimize_widget(app: AppHandle) -> CmdResult<()> {
    if let Some(w) = app.get_webview_window(win::WIDGET) {
        crate::platform::allow_user_minimize(&w);
        w.minimize()
            .map_err(|e| crate::state::invalid(e.to_string()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn frontend_errors_are_one_line() {
        assert_eq!(super::one_line("a\nb\r\tc"), "a b  c");
        assert_eq!(super::one_line(&"x".repeat(500)).len(), 400);
    }
}
