//! Task definitions and schedule revisions.
use chrono::{Duration, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::json;

use crate::db::Store;
use crate::error::{CoreError, CoreResult};
use crate::models::*;
use crate::time::{fmt_date, fmt_utc, parse_hhmm, parse_utc};

use super::common::{
    delete_untouched, generate_for_task, insert_event, latest_revision, load_occ_core,
    load_revisions, set_revision_at, Env,
};
use super::recurrence::{deadline_day_of, plan, validate_spec};

pub(crate) const MAX_TITLE: usize = 500;
pub(crate) const MAX_NOTES: usize = 10_000;

const TASK_SELECT: &str = "SELECT t.id, t.uuid, t.title, t.notes, t.section, t.priority, t.category_id, c.name, t.display_order,
    t.archived_utc, t.created_utc, t.updated_utc FROM tasks t LEFT JOIN categories c ON c.id = t.category_id";

fn validate_title(s: &str) -> CoreResult<String> {
    let t = s.trim();
    let n = t.chars().count();
    if n == 0 || n > MAX_TITLE {
        return Err(CoreError::invalid(format!(
            "title must be 1-{MAX_TITLE} characters"
        )));
    }
    Ok(t.to_string())
}

fn validate_notes(s: &str) -> CoreResult<String> {
    if s.chars().count() > MAX_NOTES {
        return Err(CoreError::invalid(format!(
            "notes must be at most {MAX_NOTES} characters"
        )));
    }
    Ok(s.trim_end().to_string())
}

fn check_category(conn: &Connection, id: Option<Id>) -> CoreResult<()> {
    if let Some(id) = id {
        let ok: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM categories WHERE id = ?1)",
            [id],
            |r| r.get(0),
        )?;
        if !ok {
            return Err(CoreError::not_found("category"));
        }
    }
    Ok(())
}

fn opt_time(s: Option<String>) -> Option<String> {
    s.map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .map(|t| {
            parse_hhmm(&t)
                .map(|p| p.format("%H:%M").to_string())
                .unwrap_or(t)
        })
}

/// Apply defaults: recurrence off => one-off; start date defaults to `default_start` and is
/// never earlier than `min_start` (the creation productivity day); "H:MM" times normalised.
fn normalise_spec(
    mut s: ScheduleSpec,
    default_start: NaiveDate,
    min_start: NaiveDate,
) -> ScheduleSpec {
    if s.frequency != Frequency::Once && !s.recurring {
        s.frequency = Frequency::Once;
        s.weekdays = 0;
        s.month_day = None;
        s.last_day_of_month = false;
    }
    if s.frequency == Frequency::Once {
        s.recurring = false;
    }
    s.start_date = Some(s.start_date.unwrap_or(default_start).max(min_start));
    s.due_time = opt_time(s.due_time);
    s.reminder_time = opt_time(s.reminder_time);
    s
}

fn map_task_row(r: &Row) -> rusqlite::Result<(Task, Option<String>)> {
    let ts = |i: usize| -> rusqlite::Result<chrono::DateTime<chrono::Utc>> {
        parse_utc(&r.get::<_, String>(i)?).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
        })
    };
    let archived: Option<String> = r.get(9)?;
    Ok((
        Task {
            id: r.get(0)?,
            uuid: r.get(1)?,
            title: r.get(2)?,
            notes: r.get(3)?,
            section: Section::parse(&r.get::<_, String>(4)?).unwrap_or(Section::Daily),
            priority: Priority::from_i64(r.get(5)?),
            category_id: r.get(6)?,
            category_name: r.get(7)?,
            display_order: r.get(8)?,
            archived_utc: archived
                .as_deref()
                .map(parse_utc)
                .transpose()
                .ok()
                .flatten(),
            created_utc: ts(10)?,
            updated_utc: ts(11)?,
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
            paused: false,
        },
        archived,
    ))
}

/// Fill schedule/paused from the latest revision.
fn finish_task(conn: &Connection, (mut t, archived): (Task, Option<String>)) -> CoreResult<Task> {
    if let Some(rev) = latest_revision(conn, t.id)? {
        t.schedule = rev.spec;
        t.paused = !rev.active && archived.is_none();
    }
    Ok(t)
}

pub(crate) fn load_task(conn: &Connection, id: Id) -> CoreResult<Task> {
    let row = conn
        .query_row(
            &format!("{TASK_SELECT} WHERE t.id = ?1"),
            [id],
            map_task_row,
        )
        .optional()?
        .ok_or_else(|| CoreError::not_found("task"))?;
    finish_task(conn, row)
}

fn next_display_order(conn: &Connection, section: Section) -> CoreResult<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(MAX(display_order), -1) + 1 FROM tasks WHERE section = ?1",
        [section.as_str()],
        |r| r.get(0),
    )?)
}

impl Store {
    pub fn create_task(&mut self, t: NewTask) -> CoreResult<Task> {
        let env = self.env();
        let title = validate_title(&t.title)?;
        let notes = validate_notes(&t.notes)?;
        let spec = normalise_spec(t.schedule, env.today, env.today);
        validate_spec(&spec, t.section)?;
        let tx = self.conn.transaction()?;
        check_category(&tx, t.category_id)?;
        let order = next_display_order(&tx, t.section)?;
        let now = fmt_utc(env.now);
        tx.execute(
            "INSERT INTO tasks(uuid, title, notes, section, priority, category_id, display_order, created_utc, updated_utc)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![uuid::Uuid::new_v4().to_string(), title, notes, t.section.as_str(), t.priority.to_i64(), t.category_id, order, now],
        )?;
        let id = tx.last_insert_rowid();
        let start = spec.start_date.unwrap_or(env.today);
        set_revision_at(&tx, id, start, true, &spec, &title, env.now)?;
        insert_event(
            &tx,
            id,
            None,
            EventKind::Created,
            env.now,
            json!({"section": t.section.as_str(), "frequency": spec.frequency.as_str(), "startDate": fmt_date(start)}),
        )?;
        generate_for_task(&tx, &env, id, None)?;
        tx.commit()?;
        self.mark_data_changed()?;
        self.get_task(id)
    }

    pub fn update_task(&mut self, u: TaskUpdate) -> CoreResult<Task> {
        let env = self.env();
        let tx = self.conn.transaction()?;
        let cur = load_task(&tx, u.task_id)?;
        let title = u.title.as_deref().map(validate_title).transpose()?;
        match u.scope {
            EditScope::ThisOccurrence => {
                let occ_id = u
                    .occurrence_id
                    .ok_or_else(|| CoreError::invalid("an occurrence is required for this edit"))?;
                let occ = load_occ_core(&tx, occ_id)?;
                if occ.task_id != u.task_id {
                    return Err(CoreError::invalid("occurrence does not belong to task"));
                }
                let mut fields = Vec::new();
                if let Some(t) = &title {
                    tx.execute(
                        "UPDATE occurrences SET title_snapshot = ?1 WHERE id = ?2",
                        params![t, occ_id],
                    )?;
                    fields.push("title");
                }
                if let Some(due) = u
                    .schedule
                    .as_ref()
                    .and_then(|s| s.due_time.as_deref())
                    .filter(|s| !s.trim().is_empty())
                {
                    let t = crate::time::validate_hhmm(due, "due time")?;
                    if occ.outcome != "pending" {
                        return Err(CoreError::Conflict(
                            "only pending occurrences can change deadline".into(),
                        ));
                    }
                    let day = deadline_day_of(&env.ctx, occ.effective_deadline);
                    let new_deadline = env.ctx.at_time(day, t);
                    let au = occ
                        .actionable_until
                        .max(env.ctx.day_end(deadline_day_of(&env.ctx, new_deadline)));
                    tx.execute("UPDATE occurrences SET effective_deadline_utc = ?1, actionable_until_utc = ?2 WHERE id = ?3",
                        params![fmt_utc(new_deadline), fmt_utc(au), occ_id])?;
                    fields.push("deadline");
                }
                if !fields.is_empty() {
                    insert_event(
                        &tx,
                        u.task_id,
                        Some(occ_id),
                        EventKind::Edited,
                        env.now,
                        json!({"scope": "this_occurrence", "fields": fields}),
                    )?;
                }
            }
            EditScope::ThisAndFuture => {
                let anchor = match u.occurrence_id {
                    Some(oid) => {
                        let occ = load_occ_core(&tx, oid)?;
                        if occ.task_id != u.task_id {
                            return Err(CoreError::invalid("occurrence does not belong to task"));
                        }
                        occ.scheduled_date
                    }
                    None => env.today,
                };
                let notes = u.notes.as_deref().map(validate_notes).transpose()?;
                let category = if u.clear_category {
                    Some(None)
                } else {
                    u.category_id.map(Some)
                };
                if let Some(Some(c)) = category {
                    check_category(&tx, Some(c))?;
                }
                let section = u.section.unwrap_or(cur.section);
                let latest = latest_revision(&tx, u.task_id)?
                    .ok_or_else(|| CoreError::not_found("schedule"))?;
                let created_day = env.ctx.date_of(cur.created_utc);
                let spec = match u.schedule.clone() {
                    Some(s) => {
                        let default_start = latest.spec.start_date.unwrap_or(latest.effective_from);
                        normalise_spec(s, default_start, created_day)
                    }
                    None => latest.spec.clone(),
                };
                validate_spec(&spec, section)?;

                let mut fields: Vec<&str> = Vec::new();
                let new_title = title.clone().unwrap_or_else(|| cur.title.clone());
                if new_title != cur.title {
                    fields.push("title");
                }
                if notes.as_ref().is_some_and(|n| *n != cur.notes) {
                    fields.push("notes");
                }
                if u.priority.is_some_and(|p| p != cur.priority) {
                    fields.push("priority");
                }
                if category.is_some_and(|c| c != cur.category_id) {
                    fields.push("category");
                }
                if section != cur.section {
                    fields.push("section");
                }
                let order = if section != cur.section {
                    next_display_order(&tx, section)?
                } else {
                    cur.display_order
                };
                tx.execute(
                    "UPDATE tasks SET title = ?1, notes = ?2, priority = ?3, category_id = ?4, section = ?5, display_order = ?6, updated_utc = ?7 WHERE id = ?8",
                    params![new_title, notes.unwrap_or(cur.notes.clone()), u.priority.unwrap_or(cur.priority).to_i64(),
                        category.unwrap_or(cur.category_id), section.as_str(), order, fmt_utc(env.now), u.task_id],
                )?;
                if new_title != cur.title {
                    tx.execute("UPDATE occurrences SET title_snapshot = ?1 WHERE task_id = ?2 AND outcome = 'pending' AND scheduled_date >= ?3",
                        params![new_title, u.task_id, fmt_date(anchor)])?;
                }
                let schedule_changed = spec != latest.spec || section != cur.section;
                if schedule_changed && cur.archived_utc.is_none() {
                    // Never rewrite earlier revisions (keeps pause history intact).
                    let eff = anchor.max(latest.effective_from).max(created_day);
                    set_revision_at(
                        &tx,
                        u.task_id,
                        eff,
                        latest.active,
                        &spec,
                        &new_title,
                        env.now,
                    )?;
                    let removed = delete_untouched(&tx, u.task_id, eff, false)?;
                    let created = generate_for_task(&tx, &env, u.task_id, Some(eff))?;
                    insert_event(
                        &tx,
                        u.task_id,
                        None,
                        EventKind::ScheduleChanged,
                        env.now,
                        json!({"effectiveFrom": fmt_date(eff), "removed": removed, "created": created}),
                    )?;
                } else if schedule_changed {
                    // Archived: the stored (inactive) revision gets the new definition for a later restore.
                    set_revision_at(
                        &tx,
                        u.task_id,
                        latest.effective_from,
                        false,
                        &spec,
                        &new_title,
                        env.now,
                    )?;
                    insert_event(
                        &tx,
                        u.task_id,
                        None,
                        EventKind::ScheduleChanged,
                        env.now,
                        json!({"effectiveFrom": fmt_date(latest.effective_from)}),
                    )?;
                }
                if !fields.is_empty() {
                    insert_event(
                        &tx,
                        u.task_id,
                        None,
                        EventKind::Edited,
                        env.now,
                        json!({"scope": "this_and_future", "fields": fields}),
                    )?;
                }
            }
        }
        tx.commit()?;
        self.mark_data_changed()?;
        self.get_task(u.task_id)
    }

    pub fn get_task(&self, id: Id) -> CoreResult<Task> {
        load_task(&self.conn, id)
    }

    pub fn list_tasks(&self, q: &TaskListQuery) -> CoreResult<Vec<Task>> {
        let mut sql = format!("{TASK_SELECT} WHERE (t.archived_utc IS NOT NULL) = ?1");
        let mut args: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(q.archived)];
        if let Some(s) = q.section {
            args.push(Box::new(s.as_str()));
            sql += &format!(" AND t.section = ?{}", args.len());
        }
        if let Some(c) = q.category_id {
            args.push(Box::new(c));
            sql += &format!(" AND t.category_id = ?{}", args.len());
        }
        if let Some(text) = q.text.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let pat = format!(
                "%{}%",
                text.replace('\\', "\\\\")
                    .replace('%', "\\%")
                    .replace('_', "\\_")
            );
            args.push(Box::new(pat));
            let n = args.len();
            sql +=
                &format!(" AND (t.title LIKE ?{n} ESCAPE '\\' OR t.notes LIKE ?{n} ESCAPE '\\')");
        }
        let dir = if q.descending { "DESC" } else { "ASC" };
        let order = match q.sort {
            Some(LibrarySort::Created) => format!("t.created_utc {dir}, t.id {dir}"),
            Some(LibrarySort::Alphabetical) => format!("t.title COLLATE NOCASE {dir}, t.id"),
            Some(LibrarySort::Priority) => format!("t.priority {dir}, t.display_order"),
            _ => format!("t.section, t.display_order {dir}, t.id"),
        };
        sql += &format!(" ORDER BY {order}");
        let mut st = self.conn.prepare(&sql)?;
        let rows = st
            .query_map(
                rusqlite::params_from_iter(args.iter().map(|b| b.as_ref())),
                map_task_row,
            )?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|r| finish_task(&self.conn, r))
            .collect()
    }

    pub fn duplicate_task(&mut self, id: Id) -> CoreResult<Task> {
        let env = self.env();
        let src = self.get_task(id)?;
        let mut spec = src.schedule.clone();
        spec.start_date = None;
        if spec.due_date.is_some_and(|d| d < env.today) {
            spec.due_date = None;
        }
        self.create_task(NewTask {
            title: src.title,
            notes: src.notes,
            section: src.section,
            priority: src.priority,
            category_id: src.category_id,
            schedule: spec,
        })
    }

    pub fn archive_task(&mut self, id: Id) -> CoreResult<()> {
        let env = self.env();
        let tx = self.conn.transaction()?;
        let task = load_task(&tx, id)?;
        if task.archived_utc.is_some() {
            return Ok(());
        }
        tx.execute(
            "UPDATE tasks SET archived_utc = ?1, updated_utc = ?1 WHERE id = ?2",
            params![fmt_utc(env.now), id],
        )?;
        set_revision_at(
            &tx,
            id,
            env.today,
            false,
            &task.schedule,
            &task.title,
            env.now,
        )?;
        let removed = delete_untouched(&tx, id, env.today, false)?;
        let cancelled = tx.execute("UPDATE occurrences SET outcome = 'cancelled', resolved_utc = ?1 WHERE task_id = ?2 AND outcome = 'pending'",
            params![fmt_utc(env.now), id])?;
        insert_event(
            &tx,
            id,
            None,
            EventKind::Archived,
            env.now,
            json!({"removed": removed, "cancelled": cancelled}),
        )?;
        tx.commit()?;
        self.mark_data_changed()
    }

    pub fn restore_task(&mut self, id: Id) -> CoreResult<()> {
        let env = self.env();
        let tx = self.conn.transaction()?;
        let task = load_task(&tx, id)?;
        if task.archived_utc.is_none() {
            return Ok(());
        }
        tx.execute(
            "UPDATE tasks SET archived_utc = NULL, updated_utc = ?1 WHERE id = ?2",
            params![fmt_utc(env.now), id],
        )?;
        set_revision_at(
            &tx,
            id,
            env.today,
            true,
            &task.schedule,
            &task.title,
            env.now,
        )?;
        // Occurrences cancelled by archiving that are still actionable come back.
        let revived = tx.execute(
            "UPDATE occurrences SET outcome = 'pending', resolved_utc = NULL WHERE task_id = ?1 AND outcome = 'cancelled' AND actionable_until_utc > ?2",
            params![id, fmt_utc(env.now)])?;
        let created = generate_for_task(&tx, &env, id, Some(env.today))?;
        insert_event(
            &tx,
            id,
            None,
            EventKind::Restored,
            env.now,
            json!({"revived": revived, "created": created}),
        )?;
        tx.commit()?;
        self.mark_data_changed()
    }

    /// Permanent deletion of the task and all its history.
    pub fn delete_task(&mut self, id: Id) -> CoreResult<()> {
        let n = self.conn.execute("DELETE FROM tasks WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(CoreError::not_found("task"));
        }
        self.mark_data_changed()
    }

    pub fn set_task_paused(&mut self, id: Id, paused: bool) -> CoreResult<()> {
        let env = self.env();
        let tx = self.conn.transaction()?;
        let task = load_task(&tx, id)?;
        if task.archived_utc.is_some() {
            return Err(CoreError::Conflict(
                "archived tasks cannot be paused or resumed".into(),
            ));
        }
        if task.paused == paused {
            return Ok(());
        }
        set_revision_at(
            &tx,
            id,
            env.today,
            !paused,
            &task.schedule,
            &task.title,
            env.now,
        )?;
        let payload = if paused {
            // Untouched occurrences of the current and later periods disappear while paused.
            let removed = delete_untouched(&tx, id, env.today, true)?;
            json!({"paused": true, "effectiveFrom": fmt_date(env.today), "removed": removed})
        } else {
            let created = generate_for_task(&tx, &env, id, Some(env.today))?;
            json!({"paused": false, "effectiveFrom": fmt_date(env.today), "created": created})
        };
        insert_event(&tx, id, None, EventKind::ScheduleChanged, env.now, payload)?;
        tx.commit()?;
        self.mark_data_changed()
    }

    pub fn set_priority(&mut self, id: Id, p: Priority) -> CoreResult<()> {
        let env = self.env();
        let tx = self.conn.transaction()?;
        let task = load_task(&tx, id)?;
        if task.priority == p {
            return Ok(());
        }
        tx.execute(
            "UPDATE tasks SET priority = ?1, updated_utc = ?2 WHERE id = ?3",
            params![p.to_i64(), fmt_utc(env.now), id],
        )?;
        insert_event(
            &tx,
            id,
            None,
            EventKind::PriorityChanged,
            env.now,
            json!({"from": task.priority.as_str(), "to": p.as_str()}),
        )?;
        tx.commit()?;
        self.mark_data_changed()
    }

    pub fn reorder_tasks(&mut self, section: Section, ordered_ids: &[Id]) -> CoreResult<()> {
        let tx = self.conn.transaction()?;
        for (i, id) in ordered_ids.iter().enumerate() {
            let n = tx.execute(
                "UPDATE tasks SET display_order = ?1 WHERE id = ?2 AND section = ?3",
                params![i as i64, id, section.as_str()],
            )?;
            if n == 0 {
                return Err(CoreError::invalid("task is not in this section"));
            }
        }
        tx.commit()?;
        self.mark_data_changed()
    }

    pub fn schedule_revisions(&self, id: Id) -> CoreResult<Vec<ScheduleRevision>> {
        load_task(&self.conn, id)?;
        Ok(load_revisions(&self.conn, id)?
            .into_iter()
            .map(|r| ScheduleRevision {
                id: r.id,
                effective_from: r.effective_from,
                active: r.active,
                schedule: r.spec,
                title_snapshot: r.title_snapshot,
                created_utc: r.created_utc,
            })
            .collect())
    }

    pub fn next_scheduled_date(&self, id: Id) -> CoreResult<Option<NaiveDate>> {
        let env: Env = self.env();
        let task = self.get_task(id)?;
        if task.archived_utc.is_some() || task.paused {
            return Ok(None);
        }
        let Some(rev) = latest_revision(&self.conn, id)? else {
            return Ok(None);
        };
        if task.schedule.frequency == Frequency::Once {
            let any: bool = self.conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM occurrences WHERE task_id = ?1)",
                [id],
                |r| r.get(0),
            )?;
            if any {
                return Ok(None);
            }
        }
        let mut spec = rev.spec;
        spec.start_date = Some(
            spec.start_date
                .unwrap_or(rev.effective_from)
                .max(rev.effective_from),
        );
        let from = env.today + Duration::days(1);
        Ok(plan(
            &spec,
            task.section,
            &env.ctx,
            from,
            from + Duration::days(400),
        )
        .first()
        .map(|p| p.scheduled_date))
    }
}
