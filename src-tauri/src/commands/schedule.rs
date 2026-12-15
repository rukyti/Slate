//! Personal schedule: templates, weekly commitments, deadline conflicts and the week agenda.
//! Mutations broadcast the "schedule" scope (widget commitments and conflicts depend on it)
//! and wake the scheduler; reads neither.
use chrono::NaiveDate;
use slate_core::models::{
    BlockInput, Conflict, EventColor, ScheduleBlock, ScheduleTemplate, WeekAgenda, WeekSchedule,
};
use slate_core::time::parse_date;
use tauri::{AppHandle, State};

use super::{check_id, mutate};
use crate::events::SCOPE_SCHEDULE;
use crate::state::{invalid, AppState, CmdResult};

const SCOPES: &[&str] = &[SCOPE_SCHEDULE];
/// Mirrors the core limit; checked here too so oversized payloads are rejected early.
const MAX_BLOCKS: usize = 100;
const MAX_WEEKS: u32 = 52;

fn date_arg(s: &str, field: &str) -> CmdResult<NaiveDate> {
    let s = s.trim();
    if s.len() != 10 {
        return Err(invalid(format!("{field} must be a YYYY-MM-DD date")));
    }
    parse_date(s).map_err(|_| invalid(format!("{field} must be a YYYY-MM-DD date")))
}

fn check_blocks(blocks: &[BlockInput]) -> CmdResult<()> {
    if blocks.len() > MAX_BLOCKS {
        return Err(invalid(format!("at most {MAX_BLOCKS} blocks are allowed")));
    }
    Ok(())
}

#[tauri::command(async)]
pub fn list_templates(state: State<'_, AppState>) -> CmdResult<Vec<ScheduleTemplate>> {
    state.read(|s| s.list_templates())
}

#[tauri::command(async)]
pub fn save_template(
    app: AppHandle,
    id: Option<i64>,
    name: String,
    blocks: Vec<BlockInput>,
    is_default: bool,
) -> CmdResult<ScheduleTemplate> {
    if let Some(id) = id {
        check_id(id)?;
    }
    check_blocks(&blocks)?;
    mutate(&app, SCOPES, |s| {
        s.save_template(id, name, blocks, is_default)
    })
}

#[tauri::command(async)]
pub fn delete_template(app: AppHandle, id: i64) -> CmdResult<()> {
    let id = check_id(id)?;
    mutate(&app, SCOPES, |s| s.delete_template(id))
}

#[tauri::command(async)]
pub fn week_schedule(state: State<'_, AppState>, week_of: String) -> CmdResult<WeekSchedule> {
    let d = date_arg(&week_of, "weekOf")?;
    state.read(|s| s.week_schedule(d))
}

#[tauri::command(async)]
pub fn set_week_blocks(
    app: AppHandle,
    week_of: String,
    blocks: Vec<BlockInput>,
) -> CmdResult<WeekSchedule> {
    let d = date_arg(&week_of, "weekOf")?;
    check_blocks(&blocks)?;
    mutate(&app, SCOPES, |s| s.set_week_blocks(d, blocks))
}

#[tauri::command(async)]
pub fn apply_template_to_weeks(
    app: AppHandle,
    week_of: String,
    weeks: u32,
    template_id: i64,
) -> CmdResult<Vec<WeekSchedule>> {
    let d = date_arg(&week_of, "weekOf")?;
    let template_id = check_id(template_id)?;
    if !(1..=MAX_WEEKS).contains(&weeks) {
        return Err(invalid(format!("weeks must be between 1 and {MAX_WEEKS}")));
    }
    mutate(&app, SCOPES, |s| {
        s.apply_template_to_weeks(d, weeks, template_id)
    })
}

#[tauri::command(async)]
pub fn reset_week(app: AppHandle, week_of: String) -> CmdResult<WeekSchedule> {
    let d = date_arg(&week_of, "weekOf")?;
    mutate(&app, SCOPES, |s| s.reset_week(d))
}

#[tauri::command(async)]
pub fn save_week_as_template(
    app: AppHandle,
    week_of: String,
    name: String,
) -> CmdResult<ScheduleTemplate> {
    let d = date_arg(&week_of, "weekOf")?;
    mutate(&app, SCOPES, |s| s.save_week_as_template(d, name))
}

/// One-off event on a date (an exam, an appointment); times "HH:MM", end <= start = overnight.
#[tauri::command(async)]
pub fn add_event(
    app: AppHandle,
    date: String,
    start: String,
    end: String,
    label: String,
    color: EventColor,
) -> CmdResult<ScheduleBlock> {
    let d = date_arg(&date, "date")?;
    if start.len() > 16 || end.len() > 16 || label.len() > 1024 {
        return Err(invalid("event is too long"));
    }
    mutate(&app, SCOPES, |s| s.add_event(d, start, end, label, color))
}

#[tauri::command(async)]
pub fn delete_event(app: AppHandle, id: i64) -> CmdResult<()> {
    let id = check_id(id)?;
    mutate(&app, SCOPES, |s| s.delete_event(id))
}

#[tauri::command(async)]
pub fn commitments_between(
    state: State<'_, AppState>,
    from: String,
    to: String,
) -> CmdResult<Vec<ScheduleBlock>> {
    let from = date_arg(&from, "from")?;
    let to = date_arg(&to, "to")?;
    state.read(|s| s.commitments_between(from, to))
}

#[tauri::command(async)]
pub fn check_deadline(
    state: State<'_, AppState>,
    date: String,
    due_time: Option<String>,
) -> CmdResult<Vec<Conflict>> {
    let d = date_arg(&date, "date")?;
    if due_time.as_ref().is_some_and(|t| t.len() > 16) {
        return Err(invalid("due time must be HH:MM"));
    }
    state.read(|s| s.check_deadline(d, due_time))
}

#[tauri::command(async)]
pub fn week_agenda(state: State<'_, AppState>, week_of: String) -> CmdResult<WeekAgenda> {
    let d = date_arg(&week_of, "weekOf")?;
    state.read(|s| s.week_agenda(d))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_and_block_validation() {
        assert_eq!(
            date_arg(" 2026-12-12 ", "x").unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 12).unwrap()
        );
        for bad in [
            "",
            "2026-12-32",
            "12/12/2026",
            "2026-1-01",
            "2026-12-12T00:00",
        ] {
            assert!(date_arg(bad, "x").is_err(), "{bad}");
        }
        let b = BlockInput {
            weekday: 0,
            start: "07:00".into(),
            end: "08:00".into(),
            label: "x".into(),
            color: Default::default(),
        };
        assert!(check_blocks(&vec![b.clone(); 100]).is_ok());
        assert!(check_blocks(&vec![b; 101]).is_err());
    }
}
