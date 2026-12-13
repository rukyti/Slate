//! Read-only reporting commands (no broadcast, no scheduler wake).
use slate_core::models::{
    ActivityEvent, CalendarMonth, DayDetail, Heatmap, LibraryQuery, Occurrence, OverviewStats,
    Page, StatsRange,
};
use slate_core::time::parse_date;
use tauri::State;

use crate::state::{core_err, invalid, AppState, CmdResult};

const MAX_HEATMAP_DAYS: u32 = 3 * 366;
const MAX_EVENTS: u32 = 500;

#[tauri::command(async)]
pub fn overview_stats(state: State<'_, AppState>, range: StatsRange) -> CmdResult<OverviewStats> {
    if let (Some(f), Some(t)) = (range.from, range.to) {
        if f > t {
            return Err(invalid("range start must not be after its end"));
        }
    }
    state.read(|s| s.overview_stats(&range))
}

#[tauri::command(async)]
pub fn heatmap(state: State<'_, AppState>, days: u32) -> CmdResult<Heatmap> {
    if days == 0 || days > MAX_HEATMAP_DAYS {
        return Err(invalid(format!(
            "days must be between 1 and {MAX_HEATMAP_DAYS}"
        )));
    }
    state.read(|s| s.heatmap(days))
}

#[tauri::command(async)]
pub fn query_library(
    state: State<'_, AppState>,
    query: LibraryQuery,
) -> CmdResult<Page<Occurrence>> {
    if query.text.as_ref().is_some_and(|t| t.chars().count() > 200) {
        return Err(invalid("search text is too long"));
    }
    state.read(|s| s.query_library(&query))
}

#[tauri::command(async)]
pub fn calendar_month(
    state: State<'_, AppState>,
    year: i32,
    month: u32,
) -> CmdResult<CalendarMonth> {
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) {
        return Err(invalid("invalid year or month"));
    }
    state.read(|s| s.calendar_month(year, month))
}

#[tauri::command(async)]
pub fn day_detail(state: State<'_, AppState>, date: String) -> CmdResult<DayDetail> {
    let d = parse_date(date.trim()).map_err(core_err)?;
    state.read(|s| s.day_detail(d))
}

#[tauri::command(async)]
pub fn recent_events(state: State<'_, AppState>, limit: u32) -> CmdResult<Vec<ActivityEvent>> {
    if limit == 0 || limit > MAX_EVENTS {
        return Err(invalid(format!("limit must be between 1 and {MAX_EVENTS}")));
    }
    state.read(|s| s.recent_events(limit))
}
