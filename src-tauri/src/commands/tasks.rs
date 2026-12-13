//! Task definitions and categories.
use std::collections::HashSet;

use slate_core::models::{
    Category, NewTask, Priority, Section, Task, TaskDetail, TaskListQuery, TaskUpdate,
};
use tauri::{AppHandle, State};

use super::{check_id, mutate};
use crate::events::{SCOPE_CATEGORIES, SCOPE_OCCURRENCES, SCOPE_TASKS};
use crate::state::{invalid, AppState, CmdResult};

const TASK_SCOPES: &[&str] = &[SCOPE_TASKS, SCOPE_OCCURRENCES];
const MAX_REORDER: usize = 10_000;
const MAX_QUERY_TEXT: usize = 200;

fn check_query_text(t: &Option<String>) -> CmdResult<()> {
    match t {
        Some(s) if s.chars().count() > MAX_QUERY_TEXT => Err(invalid("search text is too long")),
        _ => Ok(()),
    }
}

#[tauri::command(async)]
pub fn create_task(app: AppHandle, task: NewTask) -> CmdResult<Task> {
    if let Some(c) = task.category_id {
        check_id(c)?;
    }
    mutate(&app, TASK_SCOPES, |s| s.create_task(task))
}

#[tauri::command(async)]
pub fn update_task(app: AppHandle, update: TaskUpdate) -> CmdResult<Task> {
    check_id(update.task_id)?;
    if let Some(o) = update.occurrence_id {
        check_id(o)?;
    }
    if let Some(c) = update.category_id {
        check_id(c)?;
    }
    mutate(&app, TASK_SCOPES, |s| s.update_task(update))
}

#[tauri::command(async)]
pub fn get_task(state: State<'_, AppState>, id: i64) -> CmdResult<Task> {
    let id = check_id(id)?;
    state.read(|s| s.get_task(id))
}

#[tauri::command(async)]
pub fn list_tasks(state: State<'_, AppState>, query: TaskListQuery) -> CmdResult<Vec<Task>> {
    check_query_text(&query.text)?;
    state.read(|s| s.list_tasks(&query))
}

#[tauri::command(async)]
pub fn duplicate_task(app: AppHandle, id: i64) -> CmdResult<Task> {
    let id = check_id(id)?;
    mutate(&app, TASK_SCOPES, |s| s.duplicate_task(id))
}

#[tauri::command(async)]
pub fn archive_task(app: AppHandle, id: i64) -> CmdResult<()> {
    let id = check_id(id)?;
    mutate(&app, TASK_SCOPES, |s| s.archive_task(id))
}

#[tauri::command(async)]
pub fn restore_task(app: AppHandle, id: i64) -> CmdResult<()> {
    let id = check_id(id)?;
    mutate(&app, TASK_SCOPES, |s| s.restore_task(id))
}

/// Permanent. The UI confirms first.
#[tauri::command(async)]
pub fn delete_task(app: AppHandle, id: i64) -> CmdResult<()> {
    let id = check_id(id)?;
    mutate(&app, TASK_SCOPES, |s| s.delete_task(id))
}

#[tauri::command(async)]
pub fn set_task_paused(app: AppHandle, id: i64, paused: bool) -> CmdResult<()> {
    let id = check_id(id)?;
    mutate(&app, TASK_SCOPES, |s| s.set_task_paused(id, paused))
}

#[tauri::command(async)]
pub fn set_priority(app: AppHandle, id: i64, priority: Priority) -> CmdResult<()> {
    let id = check_id(id)?;
    mutate(&app, TASK_SCOPES, |s| s.set_priority(id, priority))
}

#[tauri::command(async)]
pub fn reorder_tasks(app: AppHandle, section: Section, ordered_ids: Vec<i64>) -> CmdResult<()> {
    if ordered_ids.len() > MAX_REORDER {
        return Err(invalid("too many tasks to reorder at once"));
    }
    let mut seen = HashSet::with_capacity(ordered_ids.len());
    for id in &ordered_ids {
        check_id(*id)?;
        if !seen.insert(*id) {
            return Err(invalid("task ids must be unique"));
        }
    }
    mutate(&app, &[SCOPE_TASKS], |s| {
        s.reorder_tasks(section, &ordered_ids)
    })
}

#[tauri::command(async)]
pub fn task_detail(state: State<'_, AppState>, id: i64) -> CmdResult<TaskDetail> {
    let id = check_id(id)?;
    state.read(|s| s.task_detail(id))
}

#[tauri::command(async)]
pub fn list_categories(state: State<'_, AppState>) -> CmdResult<Vec<Category>> {
    state.read(|s| s.list_categories())
}

#[tauri::command(async)]
pub fn create_category(app: AppHandle, name: String, color: Option<String>) -> CmdResult<Category> {
    mutate(&app, &[SCOPE_CATEGORIES], |s| {
        s.create_category(&name, color.as_deref())
    })
}

#[tauri::command(async)]
pub fn delete_category(app: AppHandle, id: i64) -> CmdResult<()> {
    let id = check_id(id)?;
    mutate(&app, &[SCOPE_CATEGORIES, SCOPE_TASKS], |s| {
        s.delete_category(id)
    })
}
