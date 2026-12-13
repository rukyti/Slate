//! Sticky-note windows (contract: docs/NOTES.md).
//!
//! Each open note is its own undecorated window labelled `note-<id>` loading the shared
//! bundle (`main.ts` routes `note-*` labels to the note app). The database `open` flag is the
//! source of truth: these helpers keep windows and the flag in step and broadcast the
//! `notes` scope.
//!
//! * Geometry: restored from `window_positions` (`note-<id>`) with the same validation as the
//!   widget; a new note cascades 28 px from the note it was created from, else from the
//!   widget, else sits at the top-right of the monitor under the cursor. Moves/resizes are
//!   saved through the shared debounced `PositionSaver`.
//! * Layering: `always_on_top` notes are topmost; the others get the widget's desktop-layer
//!   treatment for `settings.widget.desktop_mode` (`platform::apply_note_layer`).
//! * Closing (× button, `window.close()`, Alt+F4) hides the note: `open = false`, window
//!   destroyed, content kept.
use std::collections::HashMap;

use slate_core::models::{DesktopMode, Note, NoteColor, NoteQuery};
use slate_core::notes::{note_id_from_label, note_label};
use tauri::{
    AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent,
};

use super::position::{
    apply_rect, cascade_rect, current_monitors, cursor_monitor, default_widget_rect, monitor_at,
    primary_monitor, validate_saved, MonitorArea, Rect,
};
use super::{defer, tauri_err, WIDGET};

/// Sent to a note window when the OS asks it to close (Alt+F4): it flushes its autosave and
/// calls `close_note` itself.
pub const NOTE_CLOSE_EVENT: &str = "slate://note-close-requested";
use crate::events::{self, SCOPE_NOTES};
use crate::platform;
use crate::state::{AppState, CmdResult};

pub const NOTE_DEFAULT: (f64, f64) = (300.0, 320.0);
pub const NOTE_MIN: (f64, f64) = (200.0, 140.0);
/// Logical offset between a new note and the window it was created from.
pub const NOTE_CASCADE: f64 = 28.0;

const SCOPES: &[&str] = &[SCOPE_NOTES];

pub fn is_note_label(label: &str) -> bool {
    note_id_from_label(label).is_some()
}

/// Labels of the note windows that currently exist.
fn note_windows(app: &AppHandle) -> Vec<(i64, WebviewWindow)> {
    app.webview_windows()
        .into_iter()
        .filter_map(|(label, w)| note_id_from_label(&label).map(|id| (id, w)))
        .collect()
}

fn desktop_mode(app: &AppHandle) -> DesktopMode {
    app.state::<AppState>().settings().widget.desktop_mode
}

// ------------------------------------------------------------------ placement

/// Top-left corner of an existing, visible window.
fn window_origin(app: &AppHandle, label: &str) -> Option<(i32, i32)> {
    let w = app.get_webview_window(label)?;
    if !w.is_visible().unwrap_or(false) || w.is_minimized().unwrap_or(false) {
        return None;
    }
    w.outer_position().ok().map(|p| (p.x, p.y))
}

/// Where a note without a saved position goes.
fn new_note_rect(
    app: &AppHandle,
    monitors: &[MonitorArea],
    near: Option<i64>,
    self_id: i64,
) -> Option<Rect> {
    let occupied: Vec<(i32, i32)> = note_windows(app)
        .into_iter()
        .filter(|(id, _)| *id != self_id)
        .filter_map(|(_, w)| w.outer_position().ok().map(|p| (p.x, p.y)))
        .collect();
    let anchor = near
        .and_then(|id| window_origin(app, &note_label(id)))
        .or_else(|| window_origin(app, WIDGET));
    if let Some((x, y)) = anchor {
        let m = monitor_at(monitors, x as f64, y as f64)
            .cloned()
            .or_else(|| primary_monitor(app, monitors))?;
        return Some(cascade_rect(
            &m,
            (x, y),
            NOTE_DEFAULT,
            NOTE_CASCADE,
            &occupied,
        ));
    }
    let m = cursor_monitor(app)?;
    let corner = default_widget_rect(&m, NOTE_DEFAULT);
    if occupied.contains(&(corner.x, corner.y)) {
        Some(cascade_rect(
            &m,
            (corner.x, corner.y),
            NOTE_DEFAULT,
            NOTE_CASCADE,
            &occupied,
        ))
    } else {
        Some(corner)
    }
}

// ------------------------------------------------------------------ windows

/// Show a note's window, creating it if needed. Does not change the database.
pub fn show_note_window(
    app: &AppHandle,
    note: &Note,
    near: Option<i64>,
    focus: bool,
) -> CmdResult<WebviewWindow> {
    let label = note_label(note.id);
    if let Some(w) = app.get_webview_window(&label) {
        if w.is_minimized().unwrap_or(false) {
            let _ = w.unminimize();
        }
        w.show().map_err(tauri_err)?;
        if focus {
            if let Err(e) = w.set_focus() {
                log::debug!("note focus failed: {e}");
            }
        }
        return Ok(w);
    }
    let state = app.state::<AppState>();
    let mode = desktop_mode(app);
    let monitors = current_monitors(app);
    let saved = state.read(|s| s.window_position(&label)).ok().flatten();
    let had_saved = saved.is_some();
    let rect = saved
        .and_then(|p| validate_saved(&p, &monitors, NOTE_MIN, NOTE_DEFAULT, true))
        .or_else(|| new_note_rect(app, &monitors, near, note.id));
    let below = !note.always_on_top && mode != DesktopMode::Normal;
    let mut b = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
        .title("Slate note")
        .decorations(false)
        .transparent(false)
        .skip_taskbar(true)
        .resizable(true)
        .maximizable(false)
        .minimizable(false)
        .always_on_top(note.always_on_top)
        .always_on_bottom(below)
        .min_inner_size(NOTE_MIN.0, NOTE_MIN.1)
        .inner_size(NOTE_DEFAULT.0, NOTE_DEFAULT.1)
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
        // Physical pixels (the logical builder values use the creation monitor's DPI).
        apply_rect(&w, r);
        if !had_saved {
            // Persist the computed spot so the next cascade/restart sees it.
            state.positions.schedule(&label);
        }
    }
    platform::apply_note_layer(app, &w, mode, note.always_on_top);
    if focus {
        if let Err(e) = w.set_focus() {
            log::debug!("note focus failed: {e}");
        }
    }
    log::info!(
        "note window {} opened ({})",
        note.id,
        if note.always_on_top {
            "always on top"
        } else {
            mode.as_str()
        }
    );
    Ok(w)
}

/// Destroy a note's window (saving its geometry first when `save` is set).
fn destroy_note_window(app: &AppHandle, id: i64, save: bool) -> CmdResult<()> {
    let label = note_label(id);
    if let Some(w) = app.get_webview_window(&label) {
        if save {
            app.state::<AppState>().positions.flush_one(app, &label);
        }
        w.destroy().map_err(tauri_err)?;
    }
    Ok(())
}

/// Re-apply layering to a live note window (always-on-top toggled).
pub fn apply_note_layer(app: &AppHandle, note: &Note) {
    if let Some(w) = app.get_webview_window(&note_label(note.id)) {
        platform::apply_note_layer(app, &w, desktop_mode(app), note.always_on_top);
    }
}

/// Re-apply layering to every open note (the desktop mode changed).
pub fn apply_layer_all(app: &AppHandle, mode: DesktopMode) {
    let windows = note_windows(app);
    if windows.is_empty() {
        return;
    }
    let on_top: HashMap<i64, bool> = app
        .state::<AppState>()
        .read(|s| s.notes_to_reopen())
        .unwrap_or_default()
        .into_iter()
        .map(|n| (n.id, n.always_on_top))
        .collect();
    for (id, w) in windows {
        let top = on_top.get(&id).copied().unwrap_or(false);
        platform::apply_note_layer(app, &w, mode, top);
    }
}

/// Startup: reopen every open, non-archived note at its saved position (no focus).
pub fn reopen_open_notes(app: &AppHandle) {
    let state = app.state::<AppState>();
    if !state.has_store() {
        return;
    }
    let notes = match state.read(|s| s.notes_to_reopen()) {
        Ok(n) => n,
        Err(e) => {
            log::warn!("could not list notes to reopen: {}", e.code);
            return;
        }
    };
    for n in &notes {
        if let Err(e) = show_note_window(app, n, None, false) {
            log::warn!("note window {} could not be reopened: {}", n.id, e.code);
        }
    }
    if !notes.is_empty() {
        log::info!("reopened {} note window(s)", notes.len());
    }
}

/// After the database was replaced (restore): close windows of notes that are no longer
/// open, open the ones that are, and re-apply layering.
pub fn sync_windows(app: &AppHandle) {
    let state = app.state::<AppState>();
    let open: Vec<Note> = state.read(|s| s.notes_to_reopen()).unwrap_or_default();
    for (id, _) in note_windows(app) {
        if !open.iter().any(|n| n.id == id) {
            if let Err(e) = destroy_note_window(app, id, false) {
                log::warn!("note window {id} could not be closed: {}", e.code);
            }
        }
    }
    for n in &open {
        match show_note_window(app, n, None, false) {
            Ok(_) => apply_note_layer(app, n),
            Err(e) => log::warn!("note window {} could not be opened: {}", n.id, e.code),
        }
    }
}

// ------------------------------------------------------------------ operations (commands + tray)

/// A window could not be created: keep `open` truthful, unless a concurrent call created the
/// window after all (then the failure was only the duplicate label).
fn mark_closed_if_no_window(app: &AppHandle, id: i64) {
    if app.get_webview_window(&note_label(id)).is_none() {
        let _ = app
            .state::<AppState>()
            .write(|s| s.set_note_open(id, false));
    }
}

/// Create a note; with `open`, show its window (focused), cascaded from `near`.
pub fn create_note(
    app: &AppHandle,
    color: Option<NoteColor>,
    open: bool,
    near: Option<i64>,
) -> CmdResult<Note> {
    let state = app.state::<AppState>();
    let note = state.write(|s| s.create_note(color, open))?;
    let result = if open {
        show_note_window(app, &note, near, true).map(|_| ())
    } else {
        Ok(())
    };
    if let Err(e) = result {
        mark_closed_if_no_window(app, note.id);
        events::changed(app, SCOPES);
        return Err(e);
    }
    events::changed(app, SCOPES);
    Ok(note)
}

pub fn open_note(app: &AppHandle, id: i64) -> CmdResult<()> {
    let state = app.state::<AppState>();
    let note = state.write(|s| s.set_note_open(id, true))?;
    let result = show_note_window(app, &note, None, true);
    if result.is_err() {
        mark_closed_if_no_window(app, id);
    }
    events::changed(app, SCOPES);
    result.map(|_| ())
}

pub fn close_note(app: &AppHandle, id: i64) -> CmdResult<()> {
    let state = app.state::<AppState>();
    let r = state.write(|s| s.set_note_open(id, false));
    // Close the window even if the note is gone from the database.
    destroy_note_window(app, id, true)?;
    r?;
    events::changed(app, SCOPES);
    Ok(())
}

/// Open every active note (closed ones too) and focus the most recently edited one.
pub fn show_all_notes(app: &AppHandle) -> CmdResult<()> {
    let state = app.state::<AppState>();
    let notes = state.read(|s| s.list_notes(&NoteQuery::default()))?;
    let mut changed = false;
    // Oldest first so the most recently edited ends up on top.
    for n in notes.iter().rev() {
        let n = if n.open {
            n.clone()
        } else {
            changed = true;
            state.write(|s| s.set_note_open(n.id, true))?
        };
        if let Err(e) = show_note_window(app, &n, None, false) {
            log::warn!("note window {} could not be shown: {}", n.id, e.code);
            mark_closed_if_no_window(app, n.id);
        }
    }
    if let Some(first) = notes.first() {
        if let Some(w) = app.get_webview_window(&note_label(first.id)) {
            if let Err(e) = w.set_focus() {
                log::debug!("note focus failed: {e}");
            }
        }
    }
    if changed {
        events::changed(app, SCOPES);
    }
    Ok(())
}

pub fn archive_note(app: &AppHandle, id: i64) -> CmdResult<Note> {
    let note = app.state::<AppState>().write(|s| s.archive_note(id))?;
    destroy_note_window(app, id, true)?;
    events::changed(app, SCOPES);
    Ok(note)
}

pub fn delete_note(app: &AppHandle, id: i64) -> CmdResult<()> {
    app.state::<AppState>().write(|s| s.delete_note(id))?;
    // Archived notes have no window; destroy defensively without saving geometry.
    destroy_note_window(app, id, false)?;
    events::changed(app, SCOPES);
    Ok(())
}

pub fn set_always_on_top(app: &AppHandle, id: i64, on_top: bool) -> CmdResult<Note> {
    let note = app
        .state::<AppState>()
        .write(|s| s.set_note_always_on_top(id, on_top))?;
    apply_note_layer(app, &note);
    events::changed(app, SCOPES);
    Ok(note)
}

// ------------------------------------------------------------------ events

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let app = window.app_handle();
    let label = window.label();
    match event {
        WindowEvent::Moved(_)
        | WindowEvent::Resized(_)
        | WindowEvent::ScaleFactorChanged { .. } => {
            app.state::<AppState>().positions.schedule(label);
        }
        WindowEvent::CloseRequested { api, .. } => {
            // × / window.close() / Alt+F4: hide the note (open = false), keep its content.
            api.prevent_close();
            if let Some(id) = note_id_from_label(label) {
                // Let the note window save its last edits and close itself; fall back to
                // closing from here if it does not answer in time.
                use tauri::Emitter;
                let _ = window.emit_to(label, NOTE_CLOSE_EVENT, ());
                defer(app, move |app| {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    if app.get_webview_window(&note_label(id)).is_none() {
                        return;
                    }
                    if let Err(e) = close_note(app, id) {
                        log::warn!("closing note {id} failed: {}", e.code);
                    }
                });
            }
        }
        WindowEvent::Destroyed => platform::note_destroyed(label),
        _ => {}
    }
}
