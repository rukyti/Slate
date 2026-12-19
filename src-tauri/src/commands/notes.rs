//! Sticky note commands (see the "sticky notes" block in `src/services/api.ts`).
//! Every change broadcasts the `notes` scope; `note_text_to_task` broadcasts the task scopes.
//! Commands that open or close windows are async (WebView2 deadlocks when windows are created
//! from synchronous commands on Windows).
use std::sync::atomic::{AtomicBool, Ordering};

use slate_core::models::{Note, NoteColor, NoteQuery, Section, Task};
use tauri::{AppHandle, Manager, State};

use super::{check_id, mutate};
use crate::events::{self, SCOPE_NOTES, SCOPE_OCCURRENCES, SCOPE_SETTINGS, SCOPE_TASKS};
use crate::state::{invalid, AppState, CmdResult};
use crate::windows::notes as win;

const SCOPES: &[&str] = &[SCOPE_NOTES];
/// Early rejection of oversized arguments (the store enforces the exact limits).
const MAX_HTML_ARG_BYTES: usize = 200 * 1024;
const MAX_SEARCH_ARG_CHARS: usize = 1_000;
const MAX_TASK_TEXT_BYTES: usize = 200 * 1024;

#[tauri::command(async)]
pub fn list_notes(state: State<'_, AppState>, query: NoteQuery) -> CmdResult<Vec<Note>> {
    if query
        .search
        .as_ref()
        .is_some_and(|s| s.chars().count() > MAX_SEARCH_ARG_CHARS)
    {
        return Err(invalid("search text is too long"));
    }
    state.read(|s| s.list_notes(&query))
}

#[tauri::command(async)]
pub fn get_note(state: State<'_, AppState>, id: i64) -> CmdResult<Note> {
    let id = check_id(id)?;
    state.read(|s| s.get_note(id))
}

#[tauri::command(async)]
pub fn create_note(
    app: AppHandle,
    color: Option<NoteColor>,
    open: bool,
    near_id: Option<i64>,
) -> CmdResult<Note> {
    let near = near_id.map(check_id).transpose()?;
    win::create_note(&app, color, open, near)
}

#[tauri::command(async)]
pub fn save_note_content(app: AppHandle, id: i64, html: String) -> CmdResult<Note> {
    let id = check_id(id)?;
    if html.len() > MAX_HTML_ARG_BYTES {
        return Err(invalid("note is too long (limit 200 KB)"));
    }
    let state = app.state::<AppState>();
    let (note, changed) = state.write(|s| s.save_note_content(id, &html))?;
    if changed {
        events::changed(&app, SCOPES);
    }
    Ok(note)
}

#[tauri::command(async)]
pub fn set_note_color(app: AppHandle, id: i64, color: NoteColor) -> CmdResult<Note> {
    let id = check_id(id)?;
    mutate(&app, SCOPES, |s| s.set_note_color(id, color))
}

#[tauri::command(async)]
pub fn set_note_always_on_top(app: AppHandle, id: i64, on_top: bool) -> CmdResult<Note> {
    let id = check_id(id)?;
    win::set_always_on_top(&app, id, on_top)
}

#[tauri::command(async)]
pub fn set_note_tasks_open(app: AppHandle, id: i64, open: bool) -> CmdResult<Note> {
    let id = check_id(id)?;
    mutate(&app, SCOPES, |s| s.set_note_tasks_open(id, open))
}

/// Opening the main sticky's own note from the library shows the sticky instead of a second
/// window editing the same text.
#[tauri::command(async)]
pub fn open_note(app: AppHandle, id: i64) -> CmdResult<()> {
    let id = check_id(id)?;
    let state = app.state::<AppState>();
    if state.settings().widget.note_id == Some(id) {
        return crate::windows::show_widget(&app, true, true);
    }
    win::open_note(&app, id)
}

/// The sticky's note. Only the first call of a run may adopt an existing note for a sticky
/// without one; later reloads just read.
#[tauri::command(async)]
pub fn get_widget_note(state: State<'_, AppState>) -> CmdResult<Option<Note>> {
    static ADOPTED: AtomicBool = AtomicBool::new(false);
    if ADOPTED.load(Ordering::SeqCst) {
        return state.read(|s| s.widget_note());
    }
    let note = state.write(|s| s.take_widget_note())?;
    ADOPTED.store(true, Ordering::SeqCst);
    Ok(note)
}

#[tauri::command(async)]
pub fn save_widget_note(app: AppHandle, html: String) -> CmdResult<Note> {
    if html.len() > MAX_HTML_ARG_BYTES {
        return Err(invalid("note is too long (limit 200 KB)"));
    }
    let state = app.state::<AppState>();
    let (note, changed, created) = state.write(|s| s.save_widget_note(&html))?;
    if created {
        events::changed(&app, &[SCOPE_NOTES, SCOPE_SETTINGS]);
    } else if changed {
        events::changed(&app, SCOPES);
    }
    Ok(note)
}

#[tauri::command(async)]
pub fn close_note(app: AppHandle, id: i64) -> CmdResult<()> {
    let id = check_id(id)?;
    win::close_note(&app, id)
}

#[tauri::command(async)]
pub fn show_all_notes(app: AppHandle) -> CmdResult<()> {
    win::show_all_notes(&app)
}

#[tauri::command(async)]
pub fn archive_note(app: AppHandle, id: i64) -> CmdResult<Note> {
    let id = check_id(id)?;
    win::archive_note(&app, id)
}

#[tauri::command(async)]
pub fn restore_note(app: AppHandle, id: i64) -> CmdResult<Note> {
    let id = check_id(id)?;
    mutate(&app, SCOPES, |s| s.restore_note(id))
}

#[tauri::command(async)]
pub fn delete_note(app: AppHandle, id: i64) -> CmdResult<()> {
    let id = check_id(id)?;
    win::delete_note(&app, id)
}

#[tauri::command(async)]
pub fn note_text_to_task(
    app: AppHandle,
    id: i64,
    text: String,
    section: Section,
) -> CmdResult<Task> {
    let id = check_id(id)?;
    if text.len() > MAX_TASK_TEXT_BYTES {
        return Err(invalid("selected text is too long"));
    }
    mutate(&app, &[SCOPE_TASKS, SCOPE_OCCURRENCES], |s| {
        s.note_text_to_task(id, &text, section)
    })
}
