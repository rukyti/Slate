//! Free-form sticky notes (contract: docs/NOTES.md).
//!
//! Content is stored as a sanitised HTML subset (`sanitize`) together with a derived plain
//! text used for search, previews and the title. Each open note is a desktop window labelled
//! `note-<id>`; its geometry lives in `window_positions` under that label and is removed when
//! the note is deleted. Archiving closes a note; deleting removes it for good.
pub mod sanitize;
#[cfg(test)]
mod tests;

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::db::Store;
use crate::error::{CoreError, CoreResult};
use crate::models::*;
use crate::time::fmt_utc;

pub use sanitize::{sanitize as sanitize_html, Sanitized};

/// Largest accepted `content_html`, in bytes (before and after sanitising).
pub const MAX_NOTE_HTML_BYTES: usize = 200 * 1024;
/// Title length in characters.
pub const MAX_NOTE_TITLE: usize = 80;
/// Title of a task made from note text, in characters.
pub const MAX_NOTE_TASK_TITLE: usize = 200;
/// Longest accepted search string, in characters.
const MAX_SEARCH: usize = 200;

/// Window label of a note.
pub fn note_label(id: Id) -> String {
    format!("note-{id}")
}

/// Note id from a window label (`note-<positive integer>`, digits only).
pub fn note_id_from_label(label: &str) -> Option<Id> {
    let digits = label.strip_prefix("note-")?;
    if digits.is_empty() || digits.len() > 18 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|id| *id > 0)
}

const COLS: &str =
    "id, content_html, content_text, color, always_on_top, open, archived_at, created_at, updated_at, tasks_open";

fn row_to_note(r: &Row) -> rusqlite::Result<Note> {
    let text: String = r.get(2)?;
    let color: String = r.get(3)?;
    let archived_at: Option<String> = r.get(6)?;
    Ok(Note {
        id: r.get(0)?,
        title: sanitize::title_of(&text, MAX_NOTE_TITLE),
        content_html: r.get(1)?,
        content_text: text,
        color: NoteColor::parse(&color).unwrap_or(NoteColor::Purple),
        always_on_top: r.get::<_, i64>(4)? != 0,
        open: r.get::<_, i64>(5)? != 0,
        archived: archived_at.is_some(),
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
        tasks_open: r.get::<_, i64>(9)? != 0,
        archived_at,
    })
}

pub(crate) fn load_note(conn: &Connection, id: Id) -> CoreResult<Note> {
    conn.query_row(
        &format!("SELECT {COLS} FROM notes WHERE id = ?1"),
        [id],
        row_to_note,
    )
    .optional()?
    .ok_or_else(|| CoreError::not_found("note"))
}

/// Sanitise note HTML and enforce the size limit. Shared with JSON import.
pub(crate) fn clean_html(html: &str) -> CoreResult<Sanitized> {
    if html.len() > MAX_NOTE_HTML_BYTES {
        return Err(CoreError::invalid("note is too long (limit 200 KB)"));
    }
    let s = sanitize::sanitize(html);
    if s.html.len() > MAX_NOTE_HTML_BYTES {
        return Err(CoreError::invalid("note is too long (limit 200 KB)"));
    }
    Ok(s)
}

/// Task title from selected note text: trimmed, whitespace collapsed, at most 200 characters.
pub fn task_title_from_text(text: &str) -> CoreResult<String> {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let title: String = collapsed.chars().take(MAX_NOTE_TASK_TITLE).collect();
    let title = title.trim_end().to_string();
    if title.is_empty() {
        return Err(CoreError::invalid("select some text to turn into a task"));
    }
    Ok(title)
}

impl Store {
    /// Active or archived notes, most recently updated first. `search` is a case-insensitive
    /// substring match on the plain text.
    pub fn list_notes(&self, q: &NoteQuery) -> CoreResult<Vec<Note>> {
        let needle = q
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| {
                s.chars()
                    .take(MAX_SEARCH)
                    .collect::<String>()
                    .to_lowercase()
            });
        let sql = format!(
            "SELECT {COLS} FROM notes WHERE (archived_at IS NOT NULL) = ?1 ORDER BY updated_at DESC, id DESC"
        );
        let mut st = self.conn.prepare_cached(&sql)?;
        let rows = st.query_map([q.archived], row_to_note)?;
        let mut out = Vec::new();
        for n in rows {
            let n = n?;
            // Unicode-aware case folding (SQLite's lower()/LIKE only fold ASCII).
            if needle
                .as_deref()
                .is_none_or(|k| n.content_text.to_lowercase().contains(k))
            {
                out.push(n);
            }
        }
        Ok(out)
    }

    pub fn get_note(&self, id: Id) -> CoreResult<Note> {
        load_note(&self.conn, id)
    }

    /// Notes whose windows should be shown at startup: open and not archived, oldest first
    /// (so newer notes end up on top).
    pub fn notes_to_reopen(&self) -> CoreResult<Vec<Note>> {
        let mut st = self.conn.prepare_cached(&format!(
            "SELECT {COLS} FROM notes WHERE open = 1 AND archived_at IS NULL ORDER BY id"
        ))?;
        let rows = st.query_map([], row_to_note)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Create an empty note (colour defaults to the note colour in Appearance settings).
    pub fn create_note(&mut self, color: Option<NoteColor>, open: bool) -> CoreResult<Note> {
        let color = color.unwrap_or(self.settings().appearance.note_color);
        let now = fmt_utc(self.now());
        self.conn.execute(
            "INSERT INTO notes(color, open, created_at, updated_at, tasks_open) VALUES(?1, ?2, ?3, ?3, 0)",
            params![color.as_str(), open, now],
        )?;
        let id = self.conn.last_insert_rowid();
        self.mark_data_changed()?;
        self.get_note(id)
    }

    /// Autosave: re-sanitise `html`, derive the text and store both. Returns the note and
    /// whether anything changed (an identical save leaves `updated_at` alone).
    pub fn save_note_content(&mut self, id: Id, html: &str) -> CoreResult<(Note, bool)> {
        let clean = clean_html(html)?;
        let current = self.get_note(id)?;
        if current.content_html == clean.html && current.content_text == clean.text {
            return Ok((current, false));
        }
        self.conn.execute(
            "UPDATE notes SET content_html = ?2, content_text = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, clean.html, clean.text, fmt_utc(self.now())],
        )?;
        self.mark_data_changed()?;
        Ok((self.get_note(id)?, true))
    }

    pub fn set_note_color(&mut self, id: Id, color: NoteColor) -> CoreResult<Note> {
        let n = self.conn.execute(
            "UPDATE notes SET color = ?2, updated_at = CASE WHEN color = ?2 THEN updated_at ELSE ?3 END WHERE id = ?1",
            params![id, color.as_str(), fmt_utc(self.now())],
        )?;
        if n == 0 {
            return Err(CoreError::not_found("note"));
        }
        self.mark_data_changed()?;
        self.get_note(id)
    }

    /// Window layering flag (does not count as an edit: `updated_at` is unchanged).
    pub fn set_note_always_on_top(&mut self, id: Id, on_top: bool) -> CoreResult<Note> {
        let n = self.conn.execute(
            "UPDATE notes SET always_on_top = ?2 WHERE id = ?1",
            params![id, on_top],
        )?;
        if n == 0 {
            return Err(CoreError::not_found("note"));
        }
        self.get_note(id)
    }

    /// Expand or collapse the note's task section (view state: `updated_at` is unchanged).
    pub fn set_note_tasks_open(&mut self, id: Id, open: bool) -> CoreResult<Note> {
        let n = self.conn.execute(
            "UPDATE notes SET tasks_open = ?2 WHERE id = ?1",
            params![id, open],
        )?;
        if n == 0 {
            return Err(CoreError::not_found("note"));
        }
        self.get_note(id)
    }

    /// The note behind the main sticky's free text, if it has one that is still active.
    pub fn widget_note(&self) -> CoreResult<Option<Note>> {
        let Some(id) = self.settings().widget.note_id else {
            return Ok(None);
        };
        match self.get_note(id) {
            Ok(n) if !n.archived => Ok(Some(n)),
            Ok(_) | Err(CoreError::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The main sticky's note. A sticky without one takes the most recently edited active note
    /// that isn't open in its own window, so an existing note shows up instead of a blank page.
    pub fn take_widget_note(&mut self) -> CoreResult<Option<Note>> {
        if let Some(n) = self.widget_note()? {
            return Ok(Some(n));
        }
        let latest = self
            .list_notes(&NoteQuery::default())?
            .into_iter()
            .find(|n| !n.open && !n.content_text.trim().is_empty());
        if let Some(n) = &latest {
            let mut s = self.settings().clone();
            s.widget.note_id = Some(n.id);
            self.save_settings(s)?;
        }
        Ok(latest)
    }

    /// Autosave of the main sticky's text. The note is created on the first save (so an unused
    /// sticky leaves nothing in the notes library), and again if the old one was archived or
    /// deleted. Returns the note, whether it changed, and whether settings changed.
    pub fn save_widget_note(&mut self, html: &str) -> CoreResult<(Note, bool, bool)> {
        if let Some(n) = self.widget_note()? {
            let (note, changed) = self.save_note_content(n.id, html)?;
            return Ok((note, changed, false));
        }
        let clean = clean_html(html)?;
        if clean.html.is_empty() {
            return Err(CoreError::invalid("nothing to save"));
        }
        let note = self.create_note(None, false)?;
        let mut s = self.settings().clone();
        s.widget.note_id = Some(note.id);
        self.save_settings(s)?;
        let (note, _) = self.save_note_content(note.id, html)?;
        Ok((note, true, true))
    }

    /// Mark a note's window as shown/hidden. Archived notes cannot be opened (restore first).
    pub fn set_note_open(&mut self, id: Id, open: bool) -> CoreResult<Note> {
        let note = self.get_note(id)?;
        if open && note.archived {
            return Err(CoreError::invalid(
                "this note is archived; restore it before opening it",
            ));
        }
        if note.open != open {
            self.conn.execute(
                "UPDATE notes SET open = ?2 WHERE id = ?1",
                params![id, open],
            )?;
        }
        self.get_note(id)
    }

    /// Archive (also closes the note). Archiving an archived note is a no-op.
    pub fn archive_note(&mut self, id: Id) -> CoreResult<Note> {
        let note = self.get_note(id)?;
        if !note.archived {
            self.conn.execute(
                "UPDATE notes SET archived_at = ?2, open = 0 WHERE id = ?1",
                params![id, fmt_utc(self.now())],
            )?;
            self.mark_data_changed()?;
        }
        self.get_note(id)
    }

    /// Bring an archived note back as active but closed.
    pub fn restore_note(&mut self, id: Id) -> CoreResult<Note> {
        let note = self.get_note(id)?;
        if note.archived {
            self.conn.execute(
                "UPDATE notes SET archived_at = NULL, open = 0 WHERE id = ?1",
                [id],
            )?;
            self.mark_data_changed()?;
        }
        self.get_note(id)
    }

    /// Permanently delete a note and its saved window geometry.
    pub fn delete_note(&mut self, id: Id) -> CoreResult<()> {
        self.get_note(id)?;
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM notes WHERE id = ?1", [id])?;
        tx.execute(
            "DELETE FROM window_positions WHERE label = ?1",
            [note_label(id)],
        )?;
        tx.commit()?;
        self.mark_data_changed()?;
        Ok(())
    }

    /// Create a one-off task (no dates, normal priority) from selected note text.
    pub fn note_text_to_task(&mut self, id: Id, text: &str, section: Section) -> CoreResult<Task> {
        self.get_note(id)?;
        let title = task_title_from_text(text)?;
        self.create_task(NewTask {
            title,
            notes: String::new(),
            section,
            priority: Priority::Normal,
            category_id: None,
            schedule: ScheduleSpec {
                frequency: Frequency::Once,
                recurring: false,
                weekdays: 0,
                month_day: None,
                last_day_of_month: false,
                start_date: None,
                due_date: None,
                due_time: None,
                reminder_time: None,
            },
        })
    }
}
