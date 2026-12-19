//! Change broadcasting. Every mutation ends with `changed`, which emits `slate://changed`
//! to all windows, wakes the scheduler (the next due instant may have moved) and refreshes
//! the tray's progress line.
use slate_core::models::ChangeEvent;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;

pub const CHANGE_EVENT: &str = "slate://changed";
pub const NAVIGATE_EVENT: &str = "slate://navigate";
pub const FOCUS_ADD_EVENT: &str = "slate://focus-add";
/// Asks note text (note windows and the sticky) to save now; sent before Slate quits.
pub const FLUSH_NOTES_EVENT: &str = "slate://flush-notes";

pub const SCOPE_TASKS: &str = "tasks";
pub const SCOPE_OCCURRENCES: &str = "occurrences";
pub const SCOPE_SETTINGS: &str = "settings";
pub const SCOPE_CATEGORIES: &str = "categories";
pub const SCOPE_DATA: &str = "data";
pub const SCOPE_DAY: &str = "day";
/// Personal schedule (templates, weeks); affects widget commitments and conflicts.
pub const SCOPE_SCHEDULE: &str = "schedule";
/// Sticky notes (content, colour, layering, open/archived state).
pub const SCOPE_NOTES: &str = "notes";

/// Broadcast after a user-initiated mutation.
pub fn changed(app: &AppHandle, scopes: &[&str]) {
    emit_change(app, scopes);
    if let Some(state) = app.try_state::<AppState>() {
        state.scheduler.wake();
    }
}

/// Broadcast without waking the scheduler (used by the scheduler itself).
pub fn emit_change(app: &AppHandle, scopes: &[&str]) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let event = ChangeEvent {
        revision: state.next_revision(),
        scopes: scopes.iter().map(|s| s.to_string()).collect(),
    };
    if let Err(e) = app.emit(CHANGE_EVENT, event) {
        log::warn!("failed to broadcast change: {e}");
    }
    crate::tray::refresh(app);
}
