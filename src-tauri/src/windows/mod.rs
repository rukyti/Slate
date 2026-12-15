//! Window management. All windows are created from Rust and load the same frontend bundle;
//! the label selects the app (`widget`, `master`, `quickadd`).
//!
//! * widget: undecorated, transparent, with a taskbar button; placed at its saved position
//!   or the top-right of the primary monitor's work area. It takes focus only when the user
//!   asked for it (tray, switching back from the dashboard, a shortcut), never at autostart.
//!   Hiding destroys it (releases the WebView); showing recreates it.
//! * master: created on demand (80% of the work area the first time), destroyed on close
//!   (closing it leaves widget + tray).
//! * quickadd: small always-on-top focused input, centred on the monitor under the cursor,
//!   destroyed after save/cancel/blur.
//! * note-<id>: one undecorated window per open sticky note (see `notes`).
pub mod notes;
pub mod position;

use std::sync::atomic::{AtomicBool, Ordering};

use slate_core::models::Settings;
use tauri::{
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window,
    WindowEvent,
};

use crate::events::{self, FOCUS_ADD_EVENT, NAVIGATE_EVENT, SCOPE_SETTINGS};
use crate::platform;
use crate::state::{lock, payload, AppState, CmdResult};
use position::{
    apply_rect, centered_rect, current_monitors, cursor_monitor, default_widget_rect, fitted_rect,
    monitor_at, primary_monitor, validate_saved,
};

pub const WIDGET: &str = "widget";
pub const MASTER: &str = "master";
pub const QUICKADD: &str = "quickadd";

pub const WIDGET_DEFAULT: (f64, f64) = (340.0, 480.0);
pub const WIDGET_MIN: (f64, f64) = (260.0, 200.0);
pub const MASTER_MIN: (f64, f64) = (720.0, 480.0);
/// First opening: this share of the work area, up to `MASTER_MAX`.
pub const MASTER_FRACTION: f64 = 0.8;
pub const MASTER_MAX: (f64, f64) = (1440.0, 960.0);
pub const QUICKADD_WIDTH: f64 = 460.0;
pub const QUICKADD_HEIGHT: f64 = 64.0;
pub const QUICKADD_MIN_HEIGHT: f64 = 40.0;
pub const QUICKADD_MAX_HEIGHT: f64 = 720.0;

/// Set once the quick-add window has received focus, so the initial focus dance on creation
/// does not count as "blur".
static QUICKADD_HAD_FOCUS: AtomicBool = AtomicBool::new(false);

fn tauri_err(e: tauri::Error) -> slate_core::ErrorPayload {
    log::warn!("window operation failed: {e}");
    payload("window", format!("Window operation failed: {e}"))
}

fn is_open(app: &AppHandle, label: &str) -> bool {
    app.get_webview_window(label).is_some()
}

pub fn master_open(app: &AppHandle) -> bool {
    is_open(app, MASTER)
}

pub fn widget_visible(app: &AppHandle) -> bool {
    app.get_webview_window(WIDGET)
        .is_some_and(|w| w.is_visible().unwrap_or(false))
}

// ------------------------------------------------------------------ widget

/// Create the widget if it does not exist. `focus` brings a new widget to the front.
pub fn ensure_widget(app: &AppHandle, focus: bool) -> CmdResult<WebviewWindow> {
    if let Some(w) = app.get_webview_window(WIDGET) {
        return Ok(w);
    }
    let state = app.state::<AppState>();
    let settings = state.settings();
    let monitors = current_monitors(app);
    let saved = state.read(|s| s.window_position(WIDGET)).ok().flatten();
    let rect = saved
        .and_then(|p| {
            validate_saved(
                &p,
                &monitors,
                WIDGET_MIN,
                WIDGET_DEFAULT,
                settings.widget.remember_dimensions,
            )
        })
        .or_else(|| {
            primary_monitor(app, &monitors).map(|m| default_widget_rect(&m, WIDGET_DEFAULT))
        });

    let mode = settings.widget.desktop_mode;
    let below = mode != slate_core::models::DesktopMode::Normal;
    let mut b = WebviewWindowBuilder::new(app, WIDGET, WebviewUrl::App("index.html".into()))
        .title("Slate")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        // In sticky mode the widget is Slate's main window: it has a taskbar button and can
        // be minimised to it.
        .skip_taskbar(false)
        .resizable(!settings.widget.locked)
        .maximizable(false)
        .minimizable(true)
        .always_on_bottom(below)
        .min_inner_size(WIDGET_MIN.0, WIDGET_MIN.1)
        .inner_size(WIDGET_DEFAULT.0, WIDGET_DEFAULT.1)
        .focused(focus)
        .visible(true);
    if let Some(r) = rect {
        let scale = monitor_at(&monitors, r.x as f64, r.y as f64)
            .map(|m| m.scale)
            .unwrap_or(1.0);
        b = b
            .position(r.x as f64 / scale, r.y as f64 / scale)
            .inner_size(r.w as f64 / scale, r.h as f64 / scale);
    }
    let w = b.build().map_err(tauri_err)?;
    if let Some(r) = rect {
        // Re-apply in physical pixels: the logical builder values are converted with the
        // DPI of whichever monitor the window was first created on.
        apply_rect(&w, r);
    }
    let outcome = platform::apply_widget_layer(app, &w, mode, &state.session);
    *lock(&state.layer) = outcome;
    if focus {
        focus_window(&w);
    }
    log::info!("widget created ({})", outcome.as_str());
    Ok(w)
}

/// Persist `widget.visible` if it differs; broadcasts a settings change when saved.
fn persist_widget_visible(app: &AppHandle, visible: bool) {
    let state = app.state::<AppState>();
    let saved = state.write(|s| {
        let mut st: Settings = s.settings().clone();
        if st.widget.visible == visible {
            return Ok(false);
        }
        st.widget.visible = visible;
        s.save_settings(st).map(|_| true)
    });
    match saved {
        Ok(true) => events::changed(app, &[SCOPE_SETTINGS]),
        Ok(false) => {}
        Err(e) => log::debug!("widget visibility not persisted: {}", e.code),
    }
}

/// Error when hiding would leave Slate with no visible way back.
pub fn hide_guard(app: &AppHandle) -> CmdResult<()> {
    let state = app.state::<AppState>();
    if !state.tray_available() && !master_open(app) {
        return Err(payload(
            "unsupported",
            "No system tray is available on this desktop, so hiding the widget would leave Slate without any visible window. \
             Open the main window first, or run `slate --toggle-widget` to toggle it from a launcher or desktop shortcut.",
        ));
    }
    Ok(())
}

/// Show (or recreate) the widget. `focus` is for user actions (tray, switching back from the
/// dashboard, a shortcut): on Windows the foreground hook then lifts it above other apps.
pub fn show_widget(app: &AppHandle, persist: bool, focus: bool) -> CmdResult<()> {
    match app.get_webview_window(WIDGET) {
        Some(w) => {
            if w.is_minimized().unwrap_or(false) {
                let _ = w.unminimize();
            }
            w.show().map_err(tauri_err)?;
            if focus {
                focus_window(&w);
            }
        }
        None => {
            ensure_widget(app, focus)?;
        }
    }
    if persist {
        persist_widget_visible(app, true);
    }
    app.state::<AppState>().scheduler.wake();
    Ok(())
}

pub fn hide_widget(app: &AppHandle, persist: bool) -> CmdResult<()> {
    hide_guard(app)?;
    if let Some(w) = app.get_webview_window(WIDGET) {
        let state = app.state::<AppState>();
        state.positions.flush_one(app, WIDGET);
        // Destroy rather than hide: releases the WebView's memory while hidden.
        w.destroy().map_err(tauri_err)?;
    }
    if persist {
        persist_widget_visible(app, false);
    }
    Ok(())
}

pub fn toggle_widget(app: &AppHandle) -> CmdResult<()> {
    if widget_visible(app) {
        hide_widget(app, true)
    } else {
        show_widget(app, true, true)
    }
}

fn focus_window(w: &WebviewWindow) {
    if let Err(e) = w.set_focus() {
        log::debug!("{} focus failed: {e}", w.label());
    }
}

pub fn reset_widget_position(app: &AppHandle) -> CmdResult<()> {
    let state = app.state::<AppState>();
    state.read(|s| s.clear_window_position(WIDGET))?;
    if let Some(w) = app.get_webview_window(WIDGET) {
        let monitors = current_monitors(app);
        if let Some(m) = primary_monitor(app, &monitors) {
            apply_rect(&w, default_widget_rect(&m, WIDGET_DEFAULT));
            // Moving fires Moved events; persist the new default like a user move would.
            state.positions.schedule(WIDGET);
        }
    }
    Ok(())
}

pub fn set_widget_locked(app: &AppHandle, locked: bool) {
    if let Some(w) = app.get_webview_window(WIDGET) {
        if let Err(e) = w.set_resizable(!locked) {
            log::warn!("set_resizable failed: {e}");
        }
    }
}

// ------------------------------------------------------------------ master

fn valid_view(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 32
        && v.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Open (or focus) the master window. A new window receives the view as the URL hash
/// (`index.html#settings`, read by the master app at boot); an existing one gets a
/// `slate://navigate` event.
pub fn open_master(app: &AppHandle, view: Option<&str>) -> CmdResult<()> {
    let view = match view.map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) if valid_view(v) => Some(v.to_string()),
        Some(_) => return Err(crate::state::invalid("unknown view")),
        None => None,
    };
    if let Some(w) = app.get_webview_window(MASTER) {
        if w.is_minimized().unwrap_or(false) {
            let _ = w.unminimize();
        }
        w.show().map_err(tauri_err)?;
        w.set_focus().map_err(tauri_err)?;
        if let Some(v) = view {
            if let Err(e) = w.emit_to(MASTER, NAVIGATE_EVENT, serde_json::json!({ "view": v })) {
                log::warn!("navigate event failed: {e}");
            }
        }
        return Ok(());
    }
    let state = app.state::<AppState>();
    let monitors = current_monitors(app);
    let saved = state.read(|s| s.window_position(MASTER)).ok().flatten();
    let rect = saved
        .and_then(|p| validate_saved(&p, &monitors, MASTER_MIN, MASTER_MAX, true))
        .or_else(|| {
            cursor_monitor(app).map(|m| fitted_rect(&m, MASTER_FRACTION, MASTER_MIN, MASTER_MAX))
        });
    let url = match &view {
        Some(v) => format!("index.html#{v}"),
        None => "index.html".to_string(),
    };
    let mut b = WebviewWindowBuilder::new(app, MASTER, WebviewUrl::App(url.into()))
        .title("Slate")
        // The Retro dashboard draws its own title bar (drag region + min/max/close keys).
        .decorations(false)
        .min_inner_size(MASTER_MIN.0, MASTER_MIN.1)
        .inner_size(MASTER_MIN.0, MASTER_MIN.1)
        .focused(true)
        .visible(true);
    if let Some(r) = rect {
        let scale = monitor_at(&monitors, r.x as f64, r.y as f64)
            .map(|m| m.scale)
            .unwrap_or(1.0);
        b = b
            .position(r.x as f64 / scale, r.y as f64 / scale)
            .inner_size(r.w as f64 / scale, r.h as f64 / scale);
    } else {
        b = b.center();
    }
    let w = b.build().map_err(tauri_err)?;
    if let Some(r) = rect {
        apply_rect(&w, r);
    }
    focus_window(&w);
    log::info!("master window opened");
    Ok(())
}

// ------------------------------------------------------------------ quick add

pub fn open_quick_add(app: &AppHandle) -> CmdResult<()> {
    if let Some(w) = app.get_webview_window(QUICKADD) {
        w.set_focus().map_err(tauri_err)?;
        return Ok(());
    }
    QUICKADD_HAD_FOCUS.store(false, Ordering::SeqCst);
    let rect = cursor_monitor(app).map(|m| centered_rect(&m, (QUICKADD_WIDTH, QUICKADD_HEIGHT)));
    let mut b = WebviewWindowBuilder::new(app, QUICKADD, WebviewUrl::App("index.html".into()))
        .title("Slate: add task")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        // Resizable with a fixed width: GTK ignores programmatic resizes of non-resizable
        // windows, and the frontend grows the height (setSize) when advanced options open.
        .resizable(true)
        .maximizable(false)
        .minimizable(false)
        .min_inner_size(QUICKADD_WIDTH, QUICKADD_MIN_HEIGHT)
        .max_inner_size(QUICKADD_WIDTH, QUICKADD_MAX_HEIGHT)
        .inner_size(QUICKADD_WIDTH, QUICKADD_HEIGHT)
        .focused(true)
        .visible(true);
    let scale = rect
        .and_then(|_| cursor_monitor(app))
        .map(|m| m.scale)
        .unwrap_or(1.0);
    if let Some(r) = rect {
        // Logical position; the window is small and single-monitor, so DPI rounding is benign.
        b = b.position(r.x as f64 / scale, r.y as f64 / scale);
    } else {
        b = b.center();
    }
    match b.build() {
        Ok(w) => {
            if let Some(r) = rect {
                if let Err(e) = w.set_position(tauri::PhysicalPosition::new(r.x, r.y)) {
                    log::debug!("quick add position: {e}");
                }
            }
            if let Err(e) = w.set_focus() {
                log::debug!("quick add focus failed: {e}");
            }
            Ok(())
        }
        Err(e) => {
            // Fallback: the widget's inline add field.
            log::warn!(
                "quick add window could not be created ({e}); using the widget's inline input"
            );
            show_widget(app, false, false)?;
            if let Some(w) = app.get_webview_window(WIDGET) {
                let _ = w.emit_to(WIDGET, FOCUS_ADD_EVENT, ());
                let _ = w.set_focus();
            }
            Ok(())
        }
    }
}

pub fn close_quick_add(app: &AppHandle) -> CmdResult<()> {
    if let Some(w) = app.get_webview_window(QUICKADD) {
        w.destroy().map_err(tauri_err)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ events

/// Leaving the dashboard returns to the sticky view (unless the user explicitly hid the
/// widget and a tray keeps Slate reachable). Never leaves Slate without a window.
fn restore_sticky(app: &AppHandle, focus: bool) {
    let state = app.state::<AppState>();
    let wanted = !state.tray_available() || state.settings().widget.visible;
    if wanted && !widget_visible(app) {
        if let Err(e) = show_widget(app, true, focus) {
            log::warn!("could not re-show widget: {}", e.code);
        }
    }
}

/// Run work off the event-loop callback (avoids re-entrancy while a window event is being
/// dispatched and keeps the main thread responsive).
pub fn defer(app: &AppHandle, f: impl FnOnce(&AppHandle) + Send + 'static) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || f(&app));
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if notes::is_note_label(window.label()) {
        notes::on_window_event(window, event);
        return;
    }
    let app = window.app_handle();
    let state = app.state::<AppState>();
    match (window.label(), event) {
        (
            WIDGET,
            WindowEvent::Moved(_)
            | WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. },
        ) => {
            state.positions.schedule(WIDGET);
        }
        (WIDGET, WindowEvent::CloseRequested { api, .. }) => {
            // Alt+F4 / window.close(): hide (tray or master keeps Slate reachable), otherwise
            // behave like closing the only window of an app and exit.
            api.prevent_close();
            defer(app, |app| {
                if hide_widget(app, true).is_err() {
                    log::info!("widget closed without tray or main window: exiting");
                    crate::exit(app);
                }
            });
        }
        (WIDGET, WindowEvent::Destroyed) => platform::widget_destroyed(),
        (WIDGET | MASTER, WindowEvent::Focused(true)) => state.scheduler.wake(),
        (MASTER, WindowEvent::Moved(_) | WindowEvent::ScaleFactorChanged { .. }) => {
            state.positions.schedule(MASTER)
        }
        (MASTER, WindowEvent::Resized(_)) => {
            let minimised = window.is_minimized().unwrap_or(false);
            if minimised {
                if state.settings().general.minimise_to_tray && state.tray_available() {
                    // Release the WebView instead of keeping a minimised window around. The
                    // widget comes back first, without focus, so Alt+Tab and the taskbar still
                    // reach Slate.
                    defer(app, |app| {
                        restore_sticky(app, false);
                        if let Some(w) = app.get_webview_window(MASTER) {
                            let _ = w.destroy();
                        }
                    });
                }
            } else {
                state.positions.schedule(MASTER);
            }
        }
        (MASTER, WindowEvent::CloseRequested { .. }) => {
            state.positions.flush_one(app, MASTER);
            // "Close button: Quit" setting. Switching to the sticky view destroys the window
            // directly and never reaches this branch.
            if state.settings().general.close_action == slate_core::models::CloseAction::Quit {
                log::info!("dashboard closed with close_action=quit: exiting");
                defer(app, crate::exit);
            }
        }
        (MASTER, WindowEvent::Destroyed) => {
            log::info!("master window closed");
            defer(app, |app| restore_sticky(app, true));
        }
        (QUICKADD, WindowEvent::Focused(true)) => QUICKADD_HAD_FOCUS.store(true, Ordering::SeqCst),
        (QUICKADD, WindowEvent::Focused(false)) if QUICKADD_HAD_FOCUS.load(Ordering::SeqCst) => {
            defer(app, |app| {
                let _ = close_quick_add(app);
            });
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::valid_view;

    #[test]
    fn view_names_are_restricted() {
        assert!(valid_view("settings"));
        assert!(valid_view("active-tasks"));
        assert!(!valid_view("../x"));
        assert!(!valid_view("Settings"));
        assert!(!valid_view("a?b=c"));
        assert!(!valid_view(""));
    }
}
