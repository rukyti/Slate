//! Helpers shared by the engine modules: evaluation environment, activity events,
//! schedule-revision storage and occurrence generation.
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::db::Store;
use crate::error::{CoreError, CoreResult};
use crate::models::{EventKind, Frequency, Id, ScheduleSpec, Section};
use crate::time::{fmt_date, fmt_utc, parse_date, parse_utc, DayContext};

use super::recurrence::{is_whole_period, plan};

/// Generation never looks further back than this many days (long inactivity cap).
pub(crate) const LOOKBACK_DAYS: i64 = 366;
/// Scheduled dates up to this many days ahead are considered when generating, so that every
/// occurrence of a period that has already started (weeks, months) is created.
const LOOKAHEAD_DAYS: i64 = 40;

/// "Now" as seen by one engine operation (evaluated once per call).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Env {
    pub ctx: DayContext,
    pub now: DateTime<Utc>,
    pub today: NaiveDate,
}

impl Store {
    pub(crate) fn env(&self) -> Env {
        let ctx = self.ctx();
        let now = self.now();
        Env {
            ctx,
            now,
            today: ctx.date_of(now),
        }
    }
}

pub(crate) fn insert_event(
    conn: &Connection,
    task_id: Id,
    occurrence_id: Option<Id>,
    kind: EventKind,
    at: DateTime<Utc>,
    payload: serde_json::Value,
) -> CoreResult<Id> {
    conn.execute(
        "INSERT INTO activity_events(task_id, occurrence_id, kind, at_utc, payload) VALUES(?1, ?2, ?3, ?4, ?5)",
        params![task_id, occurrence_id, kind.as_str(), fmt_utc(at), payload.to_string()],
    )?;
    Ok(conn.last_insert_rowid())
}

// ---------------------------------------------------------------- revisions

#[derive(Debug, Clone)]
pub(crate) struct RevRow {
    pub id: Id,
    pub effective_from: NaiveDate,
    pub active: bool,
    pub spec: ScheduleSpec,
    pub title_snapshot: String,
    pub created_utc: DateTime<Utc>,
}

pub(crate) const REV_SELECT: &str = "SELECT id, effective_from, active, frequency, recurring, weekdays, month_day, last_day_of_month,
    start_date, due_date, due_time, reminder_time, title_snapshot, created_utc FROM schedule_revisions";

fn conv<T>(r: CoreResult<T>, i: usize) -> rusqlite::Result<T> {
    r.map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
    })
}

pub(crate) fn map_rev(r: &Row) -> rusqlite::Result<RevRow> {
    let od = |i: usize| -> rusqlite::Result<Option<NaiveDate>> {
        r.get::<_, Option<String>>(i)?
            .map(|s| conv(parse_date(&s), i))
            .transpose()
    };
    Ok(RevRow {
        id: r.get(0)?,
        effective_from: conv(parse_date(&r.get::<_, String>(1)?), 1)?,
        active: r.get(2)?,
        spec: ScheduleSpec {
            frequency: Frequency::parse(&r.get::<_, String>(3)?).unwrap_or(Frequency::Once),
            recurring: r.get(4)?,
            weekdays: r.get(5)?,
            month_day: r.get(6)?,
            last_day_of_month: r.get(7)?,
            start_date: od(8)?,
            due_date: od(9)?,
            due_time: r.get(10)?,
            reminder_time: r.get(11)?,
        },
        title_snapshot: r.get(12)?,
        created_utc: conv(parse_utc(&r.get::<_, String>(13)?), 13)?,
    })
}

/// All revisions of a task, oldest first.
pub(crate) fn load_revisions(conn: &Connection, task_id: Id) -> CoreResult<Vec<RevRow>> {
    let mut st = conn.prepare_cached(&format!(
        "{REV_SELECT} WHERE task_id = ?1 ORDER BY effective_from"
    ))?;
    let rows = st.query_map([task_id], map_rev)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn latest_revision(conn: &Connection, task_id: Id) -> CoreResult<Option<RevRow>> {
    Ok(conn
        .query_row(
            &format!("{REV_SELECT} WHERE task_id = ?1 ORDER BY effective_from DESC LIMIT 1"),
            [task_id],
            map_rev,
        )
        .optional()?)
}

/// Make `spec` (active or paused) effective from `from`: later revisions are removed (their
/// occurrences are re-pointed to the new one) and a revision on the same date is replaced in place.
pub(crate) fn set_revision_at(
    conn: &Connection,
    task_id: Id,
    from: NaiveDate,
    active: bool,
    spec: &ScheduleSpec,
    title: &str,
    now: DateTime<Utc>,
) -> CoreResult<Id> {
    let from_s = fmt_date(from);
    let existing: Option<Id> = conn
        .query_row(
            "SELECT id FROM schedule_revisions WHERE task_id = ?1 AND effective_from = ?2",
            params![task_id, from_s],
            |r| r.get(0),
        )
        .optional()?;
    let start = spec
        .start_date
        .map(fmt_date)
        .unwrap_or_else(|| from_s.clone());
    let vals = params![
        task_id,
        from_s,
        active,
        spec.frequency.as_str(),
        spec.recurring,
        spec.weekdays,
        spec.month_day,
        spec.last_day_of_month,
        start,
        spec.due_date.map(fmt_date),
        spec.due_time,
        spec.reminder_time,
        title,
        fmt_utc(now)
    ];
    let id = match existing {
        Some(id) => {
            conn.execute(
                "UPDATE schedule_revisions SET task_id=?1, effective_from=?2, active=?3, frequency=?4, recurring=?5, weekdays=?6,
                   month_day=?7, last_day_of_month=?8, start_date=?9, due_date=?10, due_time=?11, reminder_time=?12,
                   title_snapshot=?13, created_utc=?14 WHERE id = ?15",
                rusqlite::params_from_iter(vals.iter().copied().chain(std::iter::once(&id as &dyn rusqlite::ToSql))),
            )?;
            id
        }
        None => {
            conn.execute(
                "INSERT INTO schedule_revisions(task_id, effective_from, active, frequency, recurring, weekdays, month_day,
                   last_day_of_month, start_date, due_date, due_time, reminder_time, title_snapshot, created_utc)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)", vals)?;
            conn.last_insert_rowid()
        }
    };
    conn.execute(
        "UPDATE occurrences SET revision_id = ?1 WHERE revision_id IN
           (SELECT id FROM schedule_revisions WHERE task_id = ?2 AND effective_from > ?3)",
        params![id, task_id, from_s],
    )?;
    conn.execute(
        "DELETE FROM schedule_revisions WHERE task_id = ?1 AND effective_from > ?2",
        params![task_id, from_s],
    )?;
    Ok(id)
}

// ---------------------------------------------------------------- occurrences

/// Condition (on alias `o`) for an occurrence nobody has interacted with: pending, never
/// delayed, no activity events. Such rows may be deleted/regenerated by schedule changes.
pub(crate) const UNTOUCHED: &str = "o.outcome = 'pending' AND o.delay_count = 0
    AND NOT EXISTS (SELECT 1 FROM activity_events e WHERE e.occurrence_id = o.id)";

/// Delete untouched occurrences of a task whose scheduled date is on/after `from`
/// (or whose period has not ended by `from`, when `include_current_period`).
pub(crate) fn delete_untouched(
    conn: &Connection,
    task_id: Id,
    from: NaiveDate,
    include_current_period: bool,
) -> CoreResult<usize> {
    let cond = if include_current_period {
        "(o.scheduled_date >= ?2 OR o.period_end > ?2)"
    } else {
        "o.scheduled_date >= ?2"
    };
    Ok(conn.execute(
        &format!("DELETE FROM occurrences WHERE id IN (SELECT o.id FROM occurrences o WHERE o.task_id = ?1 AND {cond} AND {UNTOUCHED})"),
        params![task_id, fmt_date(from)],
    )?)
}

/// Generate the missing occurrences of one task whose period has started (period_start <= today).
///
/// `from`: explicit lower bound for scheduled dates (after schedule edits); None = incremental,
/// i.e. after the task's latest existing occurrence. Never before the first revision, never more
/// than `LOOKBACK_DAYS` back, never inside paused intervals. Idempotent (INSERT OR IGNORE on
/// UNIQUE(task_id, scheduled_date) plus a per-period check for whole-period schedules).
pub(crate) fn generate_for_task(
    conn: &Connection,
    env: &Env,
    task_id: Id,
    from: Option<NaiveDate>,
) -> CoreResult<u32> {
    let row: Option<(String, String, Option<String>)> = conn
        .query_row(
            "SELECT section, title, archived_utc FROM tasks WHERE id = ?1",
            [task_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((section, title, archived)) = row else {
        return Err(CoreError::not_found("task"));
    };
    if archived.is_some() {
        return Ok(0);
    }
    let section = Section::parse(&section).unwrap_or(Section::Daily);
    let revs = load_revisions(conn, task_id)?;
    let Some(first) = revs.first() else {
        return Ok(0);
    };

    let lower = match from {
        Some(f) => f,
        None => {
            let last: Option<String> = conn.query_row(
                "SELECT MAX(scheduled_date) FROM occurrences WHERE task_id = ?1",
                [task_id],
                |r| r.get(0),
            )?;
            match last {
                Some(s) => parse_date(&s)? + Duration::days(1),
                None => first.effective_from,
            }
        }
    };
    let lo = lower
        .max(first.effective_from)
        .max(env.today - Duration::days(LOOKBACK_DAYS));
    let hi = env.today + Duration::days(LOOKAHEAD_DAYS);
    if lo > hi {
        return Ok(0);
    }

    let tz_name = env.ctx.tz.name();
    let now_s = fmt_utc(env.now);
    let mut created = 0u32;
    for (i, rev) in revs.iter().enumerate() {
        if !rev.active {
            continue;
        }
        let iend = revs
            .get(i + 1)
            .map(|n| n.effective_from - Duration::days(1))
            .unwrap_or(hi);
        let (a, b) = (lo.max(rev.effective_from), hi.min(iend));
        if a > b {
            continue;
        }
        // A revision never reaches back before its own effective date (e.g. resumed mid-week).
        let mut spec = rev.spec.clone();
        spec.start_date = Some(
            spec.start_date
                .unwrap_or(rev.effective_from)
                .max(rev.effective_from),
        );
        let whole = is_whole_period(&spec);
        for p in plan(&spec, section, &env.ctx, a, b) {
            if p.period_start > env.today {
                continue;
            }
            if whole {
                let exists: bool = if spec.frequency == Frequency::Once {
                    conn.query_row("SELECT EXISTS(SELECT 1 FROM occurrences WHERE task_id = ?1 AND outcome != 'cancelled')", [task_id], |r| r.get(0))?
                } else {
                    conn.query_row("SELECT EXISTS(SELECT 1 FROM occurrences WHERE task_id = ?1 AND period_start = ?2 AND outcome != 'cancelled')",
                        params![task_id, fmt_date(p.period_start)], |r| r.get(0))?
                };
                if exists {
                    continue;
                }
            }
            let n = conn.execute(
                "INSERT OR IGNORE INTO occurrences(uuid, task_id, revision_id, title_snapshot, section, frequency, period_start, period_end,
                   scheduled_date, timezone, original_deadline_utc, effective_deadline_utc, actionable_until_utc, deadline_day,
                   reminder_utc, created_utc)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11, ?12, ?13, ?14, ?15)",
                params![uuid::Uuid::new_v4().to_string(), task_id, rev.id, title, section.as_str(), spec.frequency.as_str(),
                    fmt_date(p.period_start), fmt_date(p.period_end), fmt_date(p.scheduled_date), tz_name,
                    fmt_utc(p.original_deadline_utc), fmt_utc(p.actionable_until_utc), fmt_date(p.deadline_day),
                    p.reminder_utc.map(fmt_utc), now_s],
            )?;
            created += n as u32;
        }
    }
    Ok(created)
}

/// Minimal occurrence state used by actions.
#[derive(Debug, Clone)]
pub(crate) struct OccCore {
    pub task_id: Id,
    pub outcome: String,
    pub scheduled_date: NaiveDate,
    pub deadline_day: NaiveDate,
    pub effective_deadline: DateTime<Utc>,
    pub actionable_until: DateTime<Utc>,
    pub due_time: Option<String>,
    pub completed_utc: Option<DateTime<Utc>>,
}

pub(crate) fn load_occ_core(conn: &Connection, id: Id) -> CoreResult<OccCore> {
    conn.query_row(
        "SELECT o.task_id, o.outcome, o.scheduled_date, o.deadline_day, o.effective_deadline_utc,
                o.actionable_until_utc, r.due_time, o.completed_utc
           FROM occurrences o LEFT JOIN schedule_revisions r ON r.id = o.revision_id WHERE o.id = ?1",
        [id],
        |r| {
            let ds = |i: usize| -> rusqlite::Result<NaiveDate> { conv(parse_date(&r.get::<_, String>(i)?), i) };
            let ts = |i: usize| -> rusqlite::Result<DateTime<Utc>> { conv(parse_utc(&r.get::<_, String>(i)?), i) };
            Ok(OccCore {
                task_id: r.get(0)?, outcome: r.get(1)?, scheduled_date: ds(2)?, deadline_day: ds(3)?,
                effective_deadline: ts(4)?, actionable_until: ts(5)?, due_time: r.get(6)?,
                completed_utc: r.get::<_, Option<String>>(7)?.map(|s| conv(parse_utc(&s), 7)).transpose()?,
            })
        },
    ).optional()?.ok_or_else(|| CoreError::not_found("occurrence"))
}
