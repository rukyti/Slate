//! JSON import with merge semantics. The file is size-limited, strictly parsed and fully
//! validated before anything is written; the writes then happen in one transaction (and,
//! for file-backed stores, after a safety backup). Content is only ever stored as data.
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

use rusqlite::{params, OptionalExtension, Transaction};

use super::format::*;
use crate::db::Store;
use crate::error::{CoreError, CoreResult};
use chrono::NaiveDate;

use crate::engine::recurrence::validate_spec;
use crate::models::{
    BackupKind, BlockInput, EventColor, EventKind, Frequency, ImportReport, NoteColor, Outcome,
    ScheduleSpec, Section,
};
use crate::notes;
use crate::schedule;
use crate::time::{fmt_date, fmt_utc, parse_date, parse_hhmm, parse_utc};

pub const MAX_IMPORT_BYTES: u64 = 50 * 1024 * 1024;
const MAX_TITLE: usize = 500;
const MAX_NOTES: usize = 10_000;
const MAX_CATEGORY: usize = 60;
const MAX_PAYLOAD: usize = 10_000;

fn bad(path: &str, msg: impl std::fmt::Display) -> CoreError {
    CoreError::Format(format!("{path}: {msg}"))
}

fn date(path: &str, field: &str, s: &str) -> CoreResult<String> {
    parse_date(s)
        .map(fmt_date)
        .map_err(|_| bad(path, format!("{field} is not a YYYY-MM-DD date")))
}
fn opt_date(path: &str, field: &str, s: &Option<String>) -> CoreResult<Option<String>> {
    s.as_deref().map(|v| date(path, field, v)).transpose()
}
fn instant(path: &str, field: &str, s: &str) -> CoreResult<String> {
    parse_utc(s)
        .map(fmt_utc)
        .map_err(|_| bad(path, format!("{field} is not an RFC 3339 timestamp")))
}
fn opt_instant(path: &str, field: &str, s: &Option<String>) -> CoreResult<Option<String>> {
    s.as_deref().map(|v| instant(path, field, v)).transpose()
}
fn hhmm(path: &str, field: &str, s: &Option<String>) -> CoreResult<Option<String>> {
    s.as_deref()
        .map(|v| {
            parse_hhmm(v)
                .map(|t| t.format("%H:%M").to_string())
                .ok_or_else(|| bad(path, format!("{field} must be HH:MM")))
        })
        .transpose()
}
fn text(path: &str, field: &str, s: &str, min: usize, max: usize) -> CoreResult<()> {
    let n = s.chars().count();
    if n < min || n > max {
        return Err(bad(path, format!("{field} must be {min}-{max} characters")));
    }
    Ok(())
}
fn enum_str<T>(path: &str, field: &str, s: &str, parse: fn(&str) -> Option<T>) -> CoreResult<()> {
    parse(s)
        .map(|_| ())
        .ok_or_else(|| bad(path, format!("{field} has unknown value {:?}", truncate(s))))
}
fn uuid(path: &str, s: &str) -> CoreResult<String> {
    uuid::Uuid::parse_str(s)
        .map(|u| u.hyphenated().to_string())
        .map_err(|_| bad(path, "uuid is not a valid UUID"))
}
fn truncate(s: &str) -> String {
    s.chars().take(32).collect()
}
fn is_hex_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit())
}

fn validate_event(path: &str, e: &mut EventDoc) -> CoreResult<String> {
    enum_str(path, "kind", &e.kind, EventKind::parse)?;
    e.at_utc = instant(path, "atUtc", &e.at_utc)?;
    let payload = serde_json::to_string(&e.payload)?;
    if payload.len() > MAX_PAYLOAD {
        return Err(bad(path, "payload too large"));
    }
    Ok(payload)
}

/// Validate and normalise the whole document in place (nothing is written yet).
fn validate(doc: &mut Document) -> CoreResult<Option<ParsedSchedule>> {
    for (i, c) in doc.categories.iter_mut().enumerate() {
        let p = format!("categories[{i}]");
        c.name = c.name.trim().to_string();
        text(&p, "name", &c.name, 1, MAX_CATEGORY)?;
        if let Some(col) = &c.color {
            if !is_hex_color(col) {
                return Err(bad(&p, "color must be #RRGGBB"));
            }
        }
        c.created_utc = instant(&p, "createdUtc", &c.created_utc)?;
    }
    let mut seen_tasks = HashSet::new();
    for (i, t) in doc.tasks.iter_mut().enumerate() {
        let p = format!("tasks[{i}]");
        t.uuid = uuid(&p, &t.uuid)?;
        if !seen_tasks.insert(t.uuid.clone()) {
            return Err(bad(&p, "duplicate task uuid in file"));
        }
        text(&p, "title", &t.title, 1, MAX_TITLE)?;
        text(&p, "notes", &t.notes, 0, MAX_NOTES)?;
        enum_str(&p, "section", &t.section, Section::parse)?;
        if !(0..=3).contains(&t.priority) {
            return Err(bad(&p, "priority must be 0-3"));
        }
        if let Some(c) = &mut t.category {
            *c = c.trim().to_string();
            text(&p, "category", c, 1, MAX_CATEGORY)?;
        }
        t.archived_utc = opt_instant(&p, "archivedUtc", &t.archived_utc)?;
        t.created_utc = instant(&p, "createdUtc", &t.created_utc)?;
        t.updated_utc = instant(&p, "updatedUtc", &t.updated_utc)?;
        if t.revisions.is_empty() {
            return Err(bad(&p, "task has no schedule revision"));
        }
        let mut revs = HashSet::new();
        for (j, r) in t.revisions.iter_mut().enumerate() {
            let p = format!("{p}.revisions[{j}]");
            r.effective_from = date(&p, "effectiveFrom", &r.effective_from)?;
            if !revs.insert(r.effective_from.clone()) {
                return Err(bad(&p, "duplicate effectiveFrom"));
            }
            enum_str(&p, "frequency", &r.frequency, Frequency::parse)?;
            if !(0..=127).contains(&r.weekdays) {
                return Err(bad(&p, "weekdays must be 0-127"));
            }
            if let Some(d) = r.month_day {
                if !(1..=31).contains(&d) {
                    return Err(bad(&p, "monthDay must be 1-31"));
                }
            }
            r.start_date = date(&p, "startDate", &r.start_date)?;
            r.due_date = opt_date(&p, "dueDate", &r.due_date)?;
            r.due_time = hhmm(&p, "dueTime", &r.due_time)?;
            r.reminder_time = hhmm(&p, "reminderTime", &r.reminder_time)?;
            text(&p, "titleSnapshot", &r.title_snapshot, 1, MAX_TITLE)?;
            r.created_utc = instant(&p, "createdUtc", &r.created_utc)?;
            let spec = ScheduleSpec {
                frequency: Frequency::parse(&r.frequency).expect("checked above"),
                recurring: r.recurring,
                weekdays: r.weekdays as u8,
                month_day: r.month_day.map(|d| d as u8),
                last_day_of_month: r.last_day_of_month,
                start_date: Some(parse_date(&r.start_date)?),
                due_date: r.due_date.as_deref().map(parse_date).transpose()?,
                due_time: r.due_time.clone(),
                reminder_time: r.reminder_time.clone(),
            };
            let section = Section::parse(&t.section).expect("checked above");
            validate_spec(&spec, section).map_err(|e| schedule_err(&p, e))?;
        }
        for (j, o) in t.occurrences.iter_mut().enumerate() {
            let p = format!("{p}.occurrences[{j}]");
            o.uuid = uuid(&p, &o.uuid)?;
            o.revision_effective_from =
                opt_date(&p, "revisionEffectiveFrom", &o.revision_effective_from)?;
            if let Some(r) = &o.revision_effective_from {
                if !revs.contains(r) {
                    return Err(bad(&p, "revisionEffectiveFrom matches no revision"));
                }
            }
            text(&p, "titleSnapshot", &o.title_snapshot, 1, MAX_TITLE)?;
            enum_str(&p, "section", &o.section, Section::parse)?;
            enum_str(&p, "frequency", &o.frequency, Frequency::parse)?;
            enum_str(&p, "outcome", &o.outcome, Outcome::parse)?;
            o.period_start = date(&p, "periodStart", &o.period_start)?;
            o.period_end = date(&p, "periodEnd", &o.period_end)?;
            if o.period_start >= o.period_end {
                return Err(bad(&p, "periodStart must be before periodEnd"));
            }
            o.scheduled_date = date(&p, "scheduledDate", &o.scheduled_date)?;
            o.deadline_day = date(&p, "deadlineDay", &o.deadline_day)?;
            o.completed_day = opt_date(&p, "completedDay", &o.completed_day)?;
            if o.timezone.parse::<chrono_tz::Tz>().is_err() {
                return Err(bad(&p, "timezone is not an IANA zone"));
            }
            o.original_deadline_utc = instant(&p, "originalDeadlineUtc", &o.original_deadline_utc)?;
            o.effective_deadline_utc =
                instant(&p, "effectiveDeadlineUtc", &o.effective_deadline_utc)?;
            o.actionable_until_utc = instant(&p, "actionableUntilUtc", &o.actionable_until_utc)?;
            o.completed_utc = opt_instant(&p, "completedUtc", &o.completed_utc)?;
            o.skipped_utc = opt_instant(&p, "skippedUtc", &o.skipped_utc)?;
            o.resolved_utc = opt_instant(&p, "resolvedUtc", &o.resolved_utc)?;
            o.reminder_utc = opt_instant(&p, "reminderUtc", &o.reminder_utc)?;
            o.created_utc = instant(&p, "createdUtc", &o.created_utc)?;
            if let Some(s) = &o.skip_reason {
                text(&p, "skipReason", s, 0, MAX_NOTES)?;
            }
            if !(0..=10_000).contains(&o.delay_count) {
                return Err(bad(&p, "delayCount out of range"));
            }
            for (k, e) in o.events.iter_mut().enumerate() {
                validate_event(&format!("{p}.events[{k}]"), e)?;
            }
        }
        for (k, e) in t.events.iter_mut().enumerate() {
            validate_event(&format!("{p}.events[{k}]"), e)?;
        }
    }
    if let Some(notes) = &mut doc.notes {
        validate_notes(notes)?;
    }
    doc.schedule.as_ref().map(validate_schedule).transpose()
}

fn validate_notes(notes: &mut [NoteDoc]) -> CoreResult<()> {
    for (i, n) in notes.iter_mut().enumerate() {
        let p = format!("notes[{i}]");
        n.content_html = notes::clean_html(&n.content_html)
            .map_err(|_| bad(&p, "contentHtml is longer than 200 KB"))?
            .html;
        enum_str(&p, "color", &n.color, NoteColor::parse)?;
        n.archived_utc = opt_instant(&p, "archivedUtc", &n.archived_utc)?;
        n.created_utc = instant(&p, "createdUtc", &n.created_utc)?;
        n.updated_utc = instant(&p, "updatedUtc", &n.updated_utc)?;
    }
    Ok(())
}

/// Insert notes (closed). A note with the same creation instant and content as an existing
/// one is the same note exported earlier: skipped. Returns the number written.
fn apply_notes(tx: &Transaction, docs: &[NoteDoc], report: &mut ImportReport) -> CoreResult<u32> {
    let (mut written, mut skipped) = (0u32, 0u32);
    for n in docs {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM notes WHERE created_at = ?1 AND content_html = ?2)",
            params![n.created_utc, n.content_html],
            |r| r.get(0),
        )?;
        if exists {
            skipped += 1;
            continue;
        }
        let text = notes::sanitize_html(&n.content_html).text;
        tx.prepare_cached(
            "INSERT INTO notes(content_html, content_text, color, always_on_top, open, archived_at, created_at, updated_at)
             VALUES(?1, ?2, ?3, ?4, 0, ?5, ?6, ?7)",
        )?
        .execute(params![
            n.content_html,
            text,
            n.color,
            n.always_on_top,
            n.archived_utc,
            n.created_utc,
            n.updated_utc
        ])?;
        written += 1;
    }
    if skipped > 0 {
        report.warnings.push(format!(
            "{skipped} note(s) were not imported because they already exist"
        ));
    }
    if written > 0 {
        log::info!("import: {written} note(s) added (closed; open them from the Notes library)");
    }
    Ok(written)
}

/// Validated schedule section, ready to write.
struct ParsedSchedule {
    templates: Vec<(String, bool, Vec<BlockInput>)>,
    weeks: Vec<(NaiveDate, Option<String>, Vec<BlockInput>)>,
    events: Vec<(NaiveDate, BlockInput)>,
}

fn schedule_err(path: &str, e: CoreError) -> CoreError {
    match e {
        CoreError::Invalid(m) => bad(path, m),
        other => other,
    }
}

fn validate_schedule(doc: &ScheduleDoc) -> CoreResult<ParsedSchedule> {
    let mut templates = Vec::new();
    let mut names = HashSet::new();
    let mut defaults = 0;
    for (i, t) in doc.templates.iter().enumerate() {
        let p = format!("schedule.templates[{i}]");
        let name = schedule::validate_name(&t.name).map_err(|e| schedule_err(&p, e))?;
        if !names.insert(name.to_lowercase()) {
            return Err(bad(&p, "duplicate template name in file"));
        }
        let mut blocks = Vec::with_capacity(t.blocks.len());
        for b in &t.blocks {
            if !(0..=6).contains(&b.weekday) {
                return Err(bad(&p, "weekday must be 0-6"));
            }
            blocks.push(BlockInput {
                weekday: b.weekday as u8,
                start: b.start.clone(),
                end: b.end.clone(),
                label: b.label.clone(),
                color: b
                    .color
                    .as_deref()
                    .and_then(EventColor::parse)
                    .unwrap_or_default(),
            });
        }
        let blocks = schedule::validate_blocks(blocks).map_err(|e| schedule_err(&p, e))?;
        defaults += t.is_default as u32;
        templates.push((name, t.is_default, blocks));
    }
    if defaults > 1 {
        return Err(bad("schedule.templates", "more than one default template"));
    }
    let mut weeks = Vec::new();
    let mut seen = HashSet::new();
    for (i, w) in doc.weeks.iter().enumerate() {
        let p = format!("schedule.weeks[{i}]");
        let monday = parse_date(&w.week_monday)
            .map_err(|_| bad(&p, "weekMonday is not a YYYY-MM-DD date"))?;
        if schedule::iso_monday(monday) != monday {
            return Err(bad(&p, "weekMonday must be a Monday"));
        }
        if !seen.insert(monday) {
            return Err(bad(&p, "duplicate week in file"));
        }
        let mut blocks = Vec::with_capacity(w.blocks.len());
        for b in &w.blocks {
            let d =
                parse_date(&b.date).map_err(|_| bad(&p, "block date is not a YYYY-MM-DD date"))?;
            let offset = (d - monday).num_days();
            if !(0..=6).contains(&offset) {
                return Err(bad(&p, "block date is outside its week"));
            }
            blocks.push(BlockInput {
                weekday: offset as u8,
                start: b.start.clone(),
                end: b.end.clone(),
                label: b.label.clone(),
                color: b
                    .color
                    .as_deref()
                    .and_then(EventColor::parse)
                    .unwrap_or_default(),
            });
        }
        let blocks = schedule::validate_blocks(blocks).map_err(|e| schedule_err(&p, e))?;
        let template = w
            .template
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string);
        weeks.push((monday, template, blocks));
    }
    let mut events = Vec::with_capacity(doc.events.len());
    for (i, e) in doc.events.iter().enumerate() {
        let p = format!("schedule.events[{i}]");
        let date = parse_date(&e.date).map_err(|_| bad(&p, "date is not a YYYY-MM-DD date"))?;
        let b = schedule::validate_block(BlockInput {
            weekday: 0,
            start: e.start.clone(),
            end: e.end.clone(),
            label: e.label.clone(),
            color: e
                .color
                .as_deref()
                .and_then(EventColor::parse)
                .unwrap_or_default(),
        })
        .map_err(|e| schedule_err(&p, e))?;
        events.push((date, b));
    }
    Ok(ParsedSchedule {
        templates,
        weeks,
        events,
    })
}

/// Merge the schedule: templates whose name already exists locally are kept as they are; a
/// file default only becomes the default when there is none; weeks already customised locally
/// are left alone; an event identical to an existing one (same date, times and label) is
/// skipped, so importing the same file twice does not double it. Returns the number of
/// templates, weeks and events written.
fn apply_schedule(
    tx: &Transaction,
    s: &ParsedSchedule,
    now: &str,
    report: &mut ImportReport,
) -> CoreResult<u32> {
    let mut written = 0u32;
    let (mut kept_templates, mut kept_weeks) = (0u32, 0u32);
    for (name, is_default, blocks) in &s.templates {
        if schedule::name_taken(tx, name, None)? {
            kept_templates += 1;
            continue;
        }
        let has_default: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM schedule_templates WHERE is_default = 1)",
            [],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT INTO schedule_templates(name, is_default, created_utc, updated_utc) VALUES(?1, ?2, ?3, ?3)",
            params![name, *is_default && !has_default, now],
        )?;
        schedule::insert_template_blocks(tx, tx.last_insert_rowid(), blocks)?;
        written += 1;
    }
    for (monday, template, blocks) in &s.weeks {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM schedule_weeks WHERE week_monday = ?1)",
            [fmt_date(*monday)],
            |r| r.get(0),
        )?;
        if exists {
            kept_weeks += 1;
            continue;
        }
        let template_id: Option<i64> = match template {
            Some(n) => {
                let lower = n.to_lowercase();
                let mut st = tx.prepare_cached("SELECT id, name FROM schedule_templates")?;
                let rows =
                    st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
                let mut found = None;
                for row in rows {
                    let (id, name) = row?;
                    if name.to_lowercase() == lower {
                        found = Some(id);
                    }
                }
                found
            }
            None => None,
        };
        schedule::write_week(tx, *monday, template_id, blocks, now)?;
        written += 1;
    }
    for (date, b) in &s.events {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM schedule_events
              WHERE date = ?1 AND start_time = ?2 AND end_time = ?3 AND label = ?4)",
            params![fmt_date(*date), b.start, b.end, b.label],
            |r| r.get(0),
        )?;
        if !exists {
            schedule::insert_event(tx, *date, b)?;
            written += 1;
        }
    }
    if kept_templates > 0 {
        report.warnings.push(format!(
            "{kept_templates} schedule template(s) were not imported because a template with the same name exists"
        ));
    }
    if kept_weeks > 0 {
        report.warnings.push(format!(
            "{kept_weeks} schedule week(s) were not imported because you already customised those weeks"
        ));
    }
    Ok(written)
}

/// Read, size-check and strictly parse an export file.
fn read_document(path: &Path) -> CoreResult<(Document, Option<ParsedSchedule>)> {
    let len = std::fs::metadata(path)?.len();
    if len > MAX_IMPORT_BYTES {
        return Err(CoreError::Format(format!(
            "import file is too large ({len} bytes; limit {MAX_IMPORT_BYTES})"
        )));
    }
    let mut raw = String::new();
    // `take` guards against the file growing between the size check and the read.
    std::fs::File::open(path)?
        .take(MAX_IMPORT_BYTES + 1)
        .read_to_string(&mut raw)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::InvalidData {
                CoreError::Format("import file is not UTF-8 text".into())
            } else {
                e.into()
            }
        })?;
    if raw.len() as u64 > MAX_IMPORT_BYTES {
        return Err(CoreError::Format("import file is too large".into()));
    }
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let header: Header = serde_json::from_str(raw)
        .map_err(|e| CoreError::Format(format!("not a valid JSON document: {e}")))?;
    if header.format.as_deref() != Some(FORMAT) {
        return Err(CoreError::Format(
            "not a Slate export (format must be \"slate-export\")".into(),
        ));
    }
    if header.version != Some(serde_json::Value::from(VERSION)) {
        return Err(CoreError::Format(format!(
            "unsupported export version (this version of Slate reads version {VERSION})"
        )));
    }
    let mut doc: Document = serde_json::from_str(raw)
        .map_err(|e| CoreError::Format(format!("invalid export file: {e}")))?;
    instant("exportedUtc", "exportedUtc", &doc.exported_utc)?;
    let schedule = validate(&mut doc)?;
    Ok((doc, schedule))
}

/// Find a category by name (case-insensitive) or create it.
fn category_id(
    tx: &Transaction,
    name: &str,
    color: Option<&str>,
    created: &str,
    cache: &mut HashMap<String, i64>,
    report: &mut ImportReport,
) -> CoreResult<i64> {
    let key = name.to_lowercase();
    if let Some(id) = cache.get(&key) {
        return Ok(*id);
    }
    let id = match tx
        .query_row(
            "SELECT id FROM categories WHERE name = ?1 COLLATE NOCASE",
            [name],
            |r| r.get(0),
        )
        .optional()?
    {
        Some(id) => id,
        None => {
            tx.execute(
                "INSERT INTO categories(name, color, created_utc) VALUES(?1, ?2, ?3)",
                params![name, color, created],
            )?;
            report.categories_added += 1;
            tx.last_insert_rowid()
        }
    };
    cache.insert(key, id);
    Ok(id)
}

fn insert_event(
    tx: &Transaction,
    task_id: i64,
    occ_id: Option<i64>,
    e: &EventDoc,
) -> CoreResult<()> {
    tx.prepare_cached("INSERT INTO activity_events(task_id, occurrence_id, kind, at_utc, payload) VALUES(?1, ?2, ?3, ?4, ?5)")?
        .execute(params![task_id, occ_id, e.kind, e.at_utc, serde_json::to_string(&e.payload)?])?;
    Ok(())
}

fn apply(tx: &Transaction, doc: &Document, now: &str, report: &mut ImportReport) -> CoreResult<()> {
    let mut cats = HashMap::new();
    for c in &doc.categories {
        category_id(
            tx,
            &c.name,
            c.color.as_deref(),
            &c.created_utc,
            &mut cats,
            report,
        )?;
    }
    let mut occ_ignored = 0u32;
    for t in &doc.tasks {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE uuid = ?1)",
            [&t.uuid],
            |r| r.get(0),
        )?;
        if exists {
            report.tasks_skipped += 1;
            continue;
        }
        let cat = t
            .category
            .as_deref()
            .map(|n| category_id(tx, n, None, now, &mut cats, report))
            .transpose()?;
        tx.prepare_cached(
            "INSERT INTO tasks(uuid, title, notes, section, priority, category_id, display_order, archived_utc, created_utc, updated_utc)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)")?
            .execute(params![t.uuid, t.title, t.notes, t.section, t.priority, cat, t.display_order, t.archived_utc, t.created_utc, t.updated_utc])?;
        let task_id = tx.last_insert_rowid();
        report.tasks_added += 1;
        let mut rev_ids = HashMap::new();
        for r in &t.revisions {
            tx.prepare_cached(
                "INSERT INTO schedule_revisions(task_id, effective_from, active, frequency, recurring, weekdays, month_day, last_day_of_month,
                    start_date, due_date, due_time, reminder_time, title_snapshot, created_utc)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)")?
                .execute(params![task_id, r.effective_from, r.active, r.frequency, r.recurring, r.weekdays, r.month_day, r.last_day_of_month,
                    r.start_date, r.due_date, r.due_time, r.reminder_time, r.title_snapshot, r.created_utc])?;
            rev_ids.insert(r.effective_from.as_str(), tx.last_insert_rowid());
        }
        for o in &t.occurrences {
            let rev = o
                .revision_effective_from
                .as_deref()
                .and_then(|r| rev_ids.get(r).copied());
            let n = tx.prepare_cached(
                "INSERT INTO occurrences(uuid, task_id, revision_id, title_snapshot, section, frequency, period_start, period_end,
                    scheduled_date, timezone, original_deadline_utc, effective_deadline_utc, actionable_until_utc, deadline_day, outcome,
                    completed_utc, completed_day, completed_late, skipped_utc, skip_reason, delay_count, resolved_utc, reminder_utc, created_utc)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24)
                 ON CONFLICT DO NOTHING")?
                .execute(params![o.uuid, task_id, rev, o.title_snapshot, o.section, o.frequency, o.period_start, o.period_end,
                    o.scheduled_date, o.timezone, o.original_deadline_utc, o.effective_deadline_utc, o.actionable_until_utc, o.deadline_day,
                    o.outcome, o.completed_utc, o.completed_day, o.completed_late, o.skipped_utc, o.skip_reason, o.delay_count,
                    o.resolved_utc, o.reminder_utc, o.created_utc])?;
            if n == 0 {
                occ_ignored += 1;
                continue;
            }
            let occ_id = tx.last_insert_rowid();
            report.occurrences_added += 1;
            for e in &o.events {
                insert_event(tx, task_id, Some(occ_id), e)?;
                report.events_added += 1;
            }
        }
        for e in &t.events {
            insert_event(tx, task_id, None, e)?;
            report.events_added += 1;
        }
    }
    if occ_ignored > 0 {
        report.warnings.push(format!("{occ_ignored} occurrence(s) were skipped because an occurrence with the same id or date already exists"));
    }
    Ok(())
}

impl Store {
    pub(crate) fn import_json_impl(
        &mut self,
        path: &Path,
        backup_dir: &Path,
    ) -> CoreResult<ImportReport> {
        let (doc, schedule) = read_document(path)?;
        if doc.schema_version > crate::db::CURRENT_SCHEMA_VERSION {
            log::info!(
                "importing export written by a newer schema (v{})",
                doc.schema_version
            );
        }
        if self.path().is_some() {
            self.backup_impl(backup_dir, BackupKind::Safety)?;
        }
        let mut report = ImportReport::default();
        let now = fmt_utc(self.now());
        let tx = self.conn.transaction()?;
        // Dropping `tx` on error rolls back every write of this import.
        apply(&tx, &doc, &now, &mut report)?;
        let schedule_written = match &schedule {
            Some(p) => apply_schedule(&tx, p, &now, &mut report)?,
            None => 0,
        };
        let notes_written = match &doc.notes {
            Some(n) => apply_notes(&tx, n, &mut report)?,
            None => 0,
        };
        tx.commit()?;
        if !doc.settings.is_null() {
            report.warnings.push(
                "settings in the file were not imported (your current settings are unchanged)"
                    .into(),
            );
        }
        if report.tasks_added > 0
            || report.categories_added > 0
            || schedule_written > 0
            || notes_written > 0
        {
            self.mark_data_changed()?;
        }
        log::info!(
            "import finished: {} tasks added, {} skipped",
            report.tasks_added,
            report.tasks_skipped
        );
        Ok(report)
    }
}
