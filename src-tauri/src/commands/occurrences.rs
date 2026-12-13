//! Widget view and occurrence actions.
use slate_core::models::{DelayChoice, Occurrence, Outcome, TodayProgress, WidgetView};
use tauri::{AppHandle, State};

use super::{check_id, mutate, opt_text};
use crate::events::SCOPE_OCCURRENCES;
use crate::state::{invalid, AppState, CmdResult};

const REASON_MAX: usize = 500;

#[tauri::command(async)]
pub fn widget_view(state: State<'_, AppState>) -> CmdResult<WidgetView> {
    state.read(|s| s.widget_view())
}

#[tauri::command(async)]
pub fn today_progress(state: State<'_, AppState>) -> CmdResult<TodayProgress> {
    state.read(|s| s.today_progress())
}

#[tauri::command(async)]
pub fn get_occurrence(state: State<'_, AppState>, id: i64) -> CmdResult<Occurrence> {
    let id = check_id(id)?;
    state.read(|s| s.get_occurrence(id))
}

#[tauri::command(async)]
pub fn complete_occurrence(app: AppHandle, id: i64) -> CmdResult<Occurrence> {
    let id = check_id(id)?;
    mutate(&app, &[SCOPE_OCCURRENCES], |s| s.complete_occurrence(id))
}

#[tauri::command(async)]
pub fn uncomplete_occurrence(app: AppHandle, id: i64) -> CmdResult<Occurrence> {
    let id = check_id(id)?;
    mutate(&app, &[SCOPE_OCCURRENCES], |s| s.uncomplete_occurrence(id))
}

#[tauri::command(async)]
pub fn skip_occurrence(app: AppHandle, id: i64, reason: Option<String>) -> CmdResult<Occurrence> {
    let id = check_id(id)?;
    let reason = opt_text(reason, REASON_MAX, "skip reason")?;
    mutate(&app, &[SCOPE_OCCURRENCES], |s| {
        s.skip_occurrence(id, reason)
    })
}

#[tauri::command(async)]
pub fn unskip_occurrence(app: AppHandle, id: i64) -> CmdResult<Occurrence> {
    let id = check_id(id)?;
    mutate(&app, &[SCOPE_OCCURRENCES], |s| s.unskip_occurrence(id))
}

#[tauri::command(async)]
pub fn delay_occurrence(
    app: AppHandle,
    id: i64,
    choice: DelayChoice,
    note: Option<String>,
) -> CmdResult<Occurrence> {
    let id = check_id(id)?;
    let note = opt_text(note, REASON_MAX, "delay note")?;
    if let DelayChoice::Custom { until_utc } = &choice {
        // Sanity bound; the engine enforces the real rules (must be in the future, etc.).
        let years = (*until_utc - chrono::Utc::now()).num_days() / 365;
        if years > 10 {
            return Err(invalid("delay date is too far in the future"));
        }
    }
    mutate(&app, &[SCOPE_OCCURRENCES], |s| {
        s.delay_occurrence(id, choice, note)
    })
}

#[tauri::command(async)]
pub fn undo_delay(app: AppHandle, id: i64) -> CmdResult<Occurrence> {
    let id = check_id(id)?;
    mutate(&app, &[SCOPE_OCCURRENCES], |s| s.undo_delay(id))
}

#[tauri::command(async)]
pub fn correct_occurrence(app: AppHandle, id: i64, outcome: Outcome) -> CmdResult<Occurrence> {
    let id = check_id(id)?;
    mutate(&app, &[SCOPE_OCCURRENCES], |s| {
        s.correct_occurrence(id, outcome)
    })
}
