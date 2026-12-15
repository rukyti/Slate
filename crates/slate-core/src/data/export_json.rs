//! JSON export. The document is streamed task by task (only one task's revisions,
//! occurrences and events are held in memory at a time) into an atomically committed file.
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

use rusqlite::Connection;

use super::format::*;
use super::fsutil::{write_json, AtomicFile};
use crate::db::Store;
use crate::error::CoreResult;
use crate::models::ExportResult;
use crate::time::fmt_utc;

fn payload_value(raw: String) -> serde_json::Value {
    // Payloads are JSON written by the engine; keep anything unparseable verbatim as a string.
    serde_json::from_str(&raw).unwrap_or(serde_json::Value::String(raw))
}

fn load_revisions(
    conn: &Connection,
    task_id: i64,
) -> CoreResult<(Vec<RevisionDoc>, HashMap<i64, String>)> {
    let mut st = conn.prepare_cached(
        "SELECT id, effective_from, active, frequency, recurring, weekdays, month_day, last_day_of_month, start_date,
                due_date, due_time, reminder_time, title_snapshot, created_utc
         FROM schedule_revisions WHERE task_id = ?1 ORDER BY effective_from")?;
    let mut ids = HashMap::new();
    let mut out = Vec::new();
    let mut rows = st.query([task_id])?;
    while let Some(r) = rows.next()? {
        let id: i64 = r.get(0)?;
        let eff: String = r.get(1)?;
        ids.insert(id, eff.clone());
        out.push(RevisionDoc {
            effective_from: eff,
            active: r.get::<_, i64>(2)? != 0,
            frequency: r.get(3)?,
            recurring: r.get::<_, i64>(4)? != 0,
            weekdays: r.get(5)?,
            month_day: r.get(6)?,
            last_day_of_month: r.get::<_, i64>(7)? != 0,
            start_date: r.get(8)?,
            due_date: r.get(9)?,
            due_time: r.get(10)?,
            reminder_time: r.get(11)?,
            title_snapshot: r.get(12)?,
            created_utc: r.get(13)?,
        });
    }
    Ok((out, ids))
}

/// Events of one task grouped by occurrence id (None = task-level).
fn load_events(conn: &Connection, task_id: i64) -> CoreResult<HashMap<Option<i64>, Vec<EventDoc>>> {
    let mut st = conn.prepare_cached("SELECT occurrence_id, kind, at_utc, payload FROM activity_events WHERE task_id = ?1 ORDER BY at_utc, id")?;
    let mut map: HashMap<Option<i64>, Vec<EventDoc>> = HashMap::new();
    let mut rows = st.query([task_id])?;
    while let Some(r) = rows.next()? {
        map.entry(r.get(0)?).or_default().push(EventDoc {
            kind: r.get(1)?,
            at_utc: r.get(2)?,
            payload: payload_value(r.get(3)?),
        });
    }
    Ok(map)
}

fn load_occurrences(
    conn: &Connection,
    task_id: i64,
    revs: &HashMap<i64, String>,
    events: &mut HashMap<Option<i64>, Vec<EventDoc>>,
) -> CoreResult<Vec<OccurrenceDoc>> {
    let mut st = conn.prepare_cached(
        "SELECT id, uuid, revision_id, title_snapshot, section, frequency, period_start, period_end, scheduled_date, timezone,
                original_deadline_utc, effective_deadline_utc, actionable_until_utc, deadline_day, outcome, completed_utc,
                completed_day, completed_late, skipped_utc, skip_reason, delay_count, resolved_utc, reminder_utc, created_utc
         FROM occurrences WHERE task_id = ?1 ORDER BY scheduled_date, id")?;
    let mut out = Vec::new();
    let mut rows = st.query([task_id])?;
    while let Some(r) = rows.next()? {
        let id: i64 = r.get(0)?;
        let rev: Option<i64> = r.get(2)?;
        out.push(OccurrenceDoc {
            uuid: r.get(1)?,
            revision_effective_from: rev.and_then(|x| revs.get(&x).cloned()),
            title_snapshot: r.get(3)?,
            section: r.get(4)?,
            frequency: r.get(5)?,
            period_start: r.get(6)?,
            period_end: r.get(7)?,
            scheduled_date: r.get(8)?,
            timezone: r.get(9)?,
            original_deadline_utc: r.get(10)?,
            effective_deadline_utc: r.get(11)?,
            actionable_until_utc: r.get(12)?,
            deadline_day: r.get(13)?,
            outcome: r.get(14)?,
            completed_utc: r.get(15)?,
            completed_day: r.get(16)?,
            completed_late: r.get::<_, i64>(17)? != 0,
            skipped_utc: r.get(18)?,
            skip_reason: r.get(19)?,
            delay_count: r.get(20)?,
            resolved_utc: r.get(21)?,
            reminder_utc: r.get(22)?,
            created_utc: r.get(23)?,
            events: events.remove(&Some(id)).unwrap_or_default(),
        });
    }
    Ok(out)
}

fn load_notes(conn: &Connection) -> CoreResult<Vec<NoteDoc>> {
    let mut st = conn.prepare(
        "SELECT content_html, color, always_on_top, archived_at, created_at, updated_at
           FROM notes ORDER BY id",
    )?;
    let rows = st.query_map([], |r| {
        Ok(NoteDoc {
            content_html: r.get(0)?,
            color: r.get(1)?,
            always_on_top: r.get::<_, i64>(2)? != 0,
            archived_utc: r.get(3)?,
            created_utc: r.get(4)?,
            updated_utc: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn load_schedule(conn: &Connection) -> CoreResult<ScheduleDoc> {
    let mut templates = Vec::new();
    {
        let mut st = conn.prepare(
            "SELECT id, name, is_default FROM schedule_templates ORDER BY name COLLATE NOCASE, id",
        )?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let id: i64 = r.get(0)?;
            let blocks = crate::schedule::template_blocks(conn, id)?
                .into_iter()
                .map(|b| TemplateBlockDoc {
                    weekday: b.weekday as i64,
                    start: b.start,
                    end: b.end,
                    label: b.label,
                    color: Some(b.color.as_str().to_string()),
                })
                .collect();
            templates.push(TemplateDoc {
                name: r.get(1)?,
                is_default: r.get(2)?,
                blocks,
            });
        }
    }
    let mut weeks = Vec::new();
    {
        let mut st = conn.prepare(
            "SELECT w.week_monday, t.name FROM schedule_weeks w
               LEFT JOIN schedule_templates t ON t.id = w.template_id ORDER BY w.week_monday",
        )?;
        let mut bst = conn.prepare(
            "SELECT date, start_time, end_time, label, color FROM week_blocks
              WHERE week_monday = ?1 ORDER BY date, start_time, end_time, id",
        )?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let monday: String = r.get(0)?;
            let blocks = bst
                .query_map([&monday], |b| {
                    Ok(WeekBlockDoc {
                        date: b.get(0)?,
                        start: b.get(1)?,
                        end: b.get(2)?,
                        label: b.get(3)?,
                        color: Some(b.get(4)?),
                    })
                })?
                .collect::<Result<_, _>>()?;
            weeks.push(WeekDoc {
                week_monday: monday,
                template: r.get(1)?,
                blocks,
            });
        }
    }
    let mut st = conn.prepare(
        "SELECT date, start_time, end_time, label, color FROM schedule_events
          ORDER BY date, start_time, end_time, id",
    )?;
    let events = st
        .query_map([], |r| {
            Ok(ScheduleEventDoc {
                date: r.get(0)?,
                start: r.get(1)?,
                end: r.get(2)?,
                label: r.get(3)?,
                color: Some(r.get(4)?),
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(ScheduleDoc {
        templates,
        weeks,
        events,
    })
}

impl Store {
    pub(crate) fn export_json_impl(&self, path: &Path) -> CoreResult<ExportResult> {
        // One read transaction so the document is a consistent snapshot.
        let tx = self.conn.unchecked_transaction()?;
        let conn: &Connection = &tx;
        let mut out = AtomicFile::create(path)?;
        let head = serde_json::json!({
            "format": FORMAT, "version": VERSION, "exportedUtc": fmt_utc(self.now()),
            "appVersion": env!("CARGO_PKG_VERSION"), "schemaVersion": self.schema_version()?,
        });
        let head = serde_json::to_string(&head)?;
        out.write_all(&head.as_bytes()[..head.len() - 1])?; // reopen the object to append arrays
        out.write_all(b",\"categories\":[")?;
        {
            let mut st = conn.prepare(
                "SELECT name, color, created_utc FROM categories ORDER BY name COLLATE NOCASE",
            )?;
            let mut rows = st.query([])?;
            let mut first = true;
            while let Some(r) = rows.next()? {
                if !first {
                    out.write_all(b",")?;
                }
                first = false;
                write_json(
                    &mut out,
                    &CategoryDoc {
                        name: r.get(0)?,
                        color: r.get(1)?,
                        created_utc: r.get(2)?,
                    },
                )?;
            }
        }
        out.write_all(b"],\"tasks\":[")?;
        let mut tasks = 0u64;
        {
            let mut st = conn.prepare(
                "SELECT t.id, t.uuid, t.title, t.notes, t.section, t.priority, c.name, t.display_order, t.archived_utc, t.created_utc, t.updated_utc
                 FROM tasks t LEFT JOIN categories c ON c.id = t.category_id ORDER BY t.id")?;
            let mut rows = st.query([])?;
            while let Some(r) = rows.next()? {
                let task_id: i64 = r.get(0)?;
                let (revisions, rev_ids) = load_revisions(conn, task_id)?;
                let mut events = load_events(conn, task_id)?;
                let occurrences = load_occurrences(conn, task_id, &rev_ids, &mut events)?;
                // Events whose occurrence no longer exists are kept at task level.
                let mut task_events = events.remove(&None).unwrap_or_default();
                for (_, mut orphan) in events.drain() {
                    task_events.append(&mut orphan);
                }
                let doc = TaskDoc {
                    uuid: r.get(1)?,
                    title: r.get(2)?,
                    notes: r.get(3)?,
                    section: r.get(4)?,
                    priority: r.get(5)?,
                    category: r.get(6)?,
                    display_order: r.get(7)?,
                    archived_utc: r.get(8)?,
                    created_utc: r.get(9)?,
                    updated_utc: r.get(10)?,
                    revisions,
                    occurrences,
                    events: task_events,
                };
                if tasks > 0 {
                    out.write_all(b",")?;
                }
                write_json(&mut out, &doc)?;
                tasks += 1;
            }
        }
        out.write_all(b"],\"schedule\":")?;
        write_json(&mut out, &load_schedule(conn)?)?;
        out.write_all(b",\"notes\":")?;
        write_json(&mut out, &load_notes(conn)?)?;
        out.write_all(b",\"settings\":")?;
        write_json(&mut out, self.settings())?;
        out.write_all(b"}\n")?;
        drop(tx);
        let bytes = out.commit()?;
        Ok(ExportResult {
            path: path.to_string_lossy().into_owned(),
            bytes,
            rows: tasks,
        })
    }
}
