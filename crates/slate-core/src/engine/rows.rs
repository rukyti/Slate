//! Shared row mapping for occurrences (used by engine and queries).
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::Row;

use crate::models::{Frequency, Occurrence, OccurrenceState, Outcome, Priority, Section};
use crate::time::{parse_date, parse_utc};

/// SELECT list + FROM clause for `map_occurrence`. Append WHERE/ORDER/LIMIT.
pub const OCC_SELECT: &str = "SELECT o.id, o.uuid, o.task_id, o.title_snapshot, t.notes, o.section, o.frequency, t.priority, c.name,
    o.period_start, o.period_end, o.scheduled_date, o.original_deadline_utc, o.effective_deadline_utc, o.actionable_until_utc,
    o.outcome, o.delay_count, o.completed_utc, o.completed_late, o.skipped_utc, o.skip_reason, t.display_order,
    t.archived_utc, (r.due_time IS NOT NULL) AS has_due_time
  FROM occurrences o
  JOIN tasks t ON t.id = o.task_id
  LEFT JOIN categories c ON c.id = t.category_id
  LEFT JOIN schedule_revisions r ON r.id = o.revision_id";

fn conv<T>(r: crate::error::CoreResult<T>, idx: usize) -> rusqlite::Result<T> {
    r.map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(idx, rusqlite::types::Type::Text, Box::new(e))
    })
}
fn d(row: &Row, i: usize) -> rusqlite::Result<NaiveDate> {
    conv(parse_date(&row.get::<_, String>(i)?), i)
}
fn t(row: &Row, i: usize) -> rusqlite::Result<DateTime<Utc>> {
    conv(parse_utc(&row.get::<_, String>(i)?), i)
}
fn ot(row: &Row, i: usize) -> rusqlite::Result<Option<DateTime<Utc>>> {
    row.get::<_, Option<String>>(i)?
        .map(|s| conv(parse_utc(&s), i))
        .transpose()
}

/// Map a row produced by `OCC_SELECT`. `now` and `today` (current productivity date)
/// are used to derive the display state.
pub fn map_occurrence(
    row: &Row,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> rusqlite::Result<Occurrence> {
    let outcome = Outcome::parse(&row.get::<_, String>(15)?).unwrap_or(Outcome::Pending);
    let effective_deadline_utc = t(row, 13)?;
    let delay_count: i64 = row.get(16)?;
    let period_end = d(row, 10)?;
    let (state, is_overdue) = derive_state(outcome, effective_deadline_utc, delay_count, now);
    Ok(Occurrence {
        id: row.get(0)?,
        uuid: row.get(1)?,
        task_id: row.get(2)?,
        title: row.get(3)?,
        notes: row.get(4)?,
        section: Section::parse(&row.get::<_, String>(5)?).unwrap_or(Section::Daily),
        frequency: Frequency::parse(&row.get::<_, String>(6)?).unwrap_or(Frequency::Once),
        priority: Priority::from_i64(row.get(7)?),
        category_name: row.get(8)?,
        period_start: d(row, 9)?,
        period_end,
        scheduled_date: d(row, 11)?,
        original_deadline_utc: t(row, 12)?,
        effective_deadline_utc,
        actionable_until_utc: t(row, 14)?,
        has_due_time: row.get(23)?,
        outcome,
        state,
        is_overdue,
        delay_count,
        completed_utc: ot(row, 17)?,
        completed_late: row.get(18)?,
        skipped_utc: ot(row, 19)?,
        skip_reason: row.get(20)?,
        display_order: row.get(21)?,
        from_earlier_period: period_end <= today,
        task_archived: row.get::<_, Option<String>>(22)?.is_some(),
        conflicts: Vec::new(),
    })
}

pub fn derive_state(
    outcome: Outcome,
    effective_deadline: DateTime<Utc>,
    delay_count: i64,
    now: DateTime<Utc>,
) -> (OccurrenceState, bool) {
    match outcome {
        Outcome::Completed => (OccurrenceState::Completed, false),
        Outcome::Skipped => (OccurrenceState::Skipped, false),
        Outcome::Missed => (OccurrenceState::Missed, false),
        Outcome::Cancelled => (OccurrenceState::Cancelled, false),
        Outcome::Pending if now >= effective_deadline => (OccurrenceState::Overdue, true),
        Outcome::Pending if delay_count > 0 => (OccurrenceState::Delayed, false),
        Outcome::Pending => (OccurrenceState::Pending, false),
    }
}
