//! Test fixtures for the reporting queries. Rows are inserted directly with SQL so these
//! tests do not depend on the engine (task creation / occurrence generation).
//!
//! Times are derived from `store.ctx()` (system timezone + settings), so expectations hold
//! in any zone the tests run in.
use std::sync::Arc;

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use rusqlite::{params, Connection};

use crate::db::Store;
use crate::models::{Id, Settings};
use crate::time::{fmt_date, fmt_utc, DayContext, FixedClock};

pub(crate) struct Fx {
    pub store: Store,
    pub clock: Arc<FixedClock>,
    pub ctx: DayContext,
    /// Current productivity date (a Saturday: 2026-12-12).
    pub today: NaiveDate,
    pub now: DateTime<Utc>,
    seq: std::cell::Cell<u64>,
}

pub(crate) fn date(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

impl Fx {
    pub fn new() -> Self {
        Self::with_reset("00:00")
    }

    /// Store whose productivity day starts at `reset` local time; "now" is 12:00 local after
    /// the start of productivity day 2026-12-12.
    pub fn with_reset(reset: &str) -> Self {
        let clock = Arc::new(FixedClock::new(
            Utc.with_ymd_and_hms(2026, 12, 12, 12, 0, 0).unwrap(),
        ));
        let mut store = Store::open_in_memory(clock.clone()).unwrap();
        let mut s = Settings::default();
        s.general.daily_reset_time = reset.into();
        store.save_settings(s).unwrap();
        let ctx = store.ctx();
        let today = date("2026-12-12");
        let now = ctx.day_start(today) + Duration::hours(12);
        clock.set(now);
        Self {
            store,
            clock,
            ctx,
            today,
            now,
            seq: std::cell::Cell::new(0),
        }
    }

    /// Move the clock; `today` follows.
    pub fn set_now(&mut self, t: DateTime<Utc>) {
        self.clock.set(t);
        self.now = t;
        self.today = self.ctx.date_of(t);
    }

    pub fn conn(&self) -> &Connection {
        &self.store.conn
    }

    pub fn d(&self, days_from_today: i64) -> NaiveDate {
        self.today + Duration::days(days_from_today)
    }

    fn next_uuid(&self) -> String {
        let n = self.seq.get() + 1;
        self.seq.set(n);
        format!("00000000-0000-4000-8000-{n:012}")
    }

    pub fn category(&self, name: &str) -> Id {
        self.conn()
            .execute(
                "INSERT INTO categories(name, created_utc) VALUES(?1, ?2)",
                params![name, fmt_utc(self.now)],
            )
            .unwrap();
        self.conn().last_insert_rowid()
    }

    pub fn task(&self, title: &str) -> Id {
        self.task_with(title, TaskOpts::default())
    }

    pub fn task_with(&self, title: &str, o: TaskOpts) -> Id {
        let created = fmt_utc(self.now - Duration::days(3000));
        self.conn().execute(
            "INSERT INTO tasks(uuid, title, notes, section, priority, category_id, display_order, created_utc, updated_utc)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![self.next_uuid(), title, o.notes, o.section, o.priority, o.category_id, o.display_order, created],
        ).unwrap();
        let id = self.conn().last_insert_rowid();
        self.conn().execute(
            "INSERT INTO schedule_revisions(task_id, effective_from, frequency, start_date, title_snapshot, created_utc, due_time)
             VALUES(?1, '2018-01-01', ?2, '2018-01-01', ?3, ?4, ?5)",
            params![id, o.frequency, title, created, o.due_time],
        ).unwrap();
        id
    }

    /// Occurrence builder with daily-period defaults for `scheduled`.
    pub fn occ(&self, task_id: Id, scheduled: NaiveDate) -> OccB {
        let end = self.ctx.day_end(scheduled);
        OccB {
            task_id,
            title: None,
            section: "daily",
            frequency: "daily",
            period_start: scheduled,
            period_end: scheduled + Duration::days(1),
            scheduled,
            original_deadline: end,
            effective_deadline: end,
            actionable_until: end,
            deadline_day: scheduled,
            outcome: "pending",
            completed_utc: None,
            completed_late: false,
            skipped_utc: None,
            skip_reason: None,
            delay_count: 0,
            created_utc: self.ctx.day_start(scheduled),
        }
    }

    pub fn event(
        &self,
        task_id: Id,
        occ: Option<Id>,
        kind: &str,
        at: DateTime<Utc>,
        payload: &str,
    ) -> Id {
        self.conn().execute(
            "INSERT INTO activity_events(task_id, occurrence_id, kind, at_utc, payload) VALUES(?1, ?2, ?3, ?4, ?5)",
            params![task_id, occ, kind, fmt_utc(at), payload],
        ).unwrap();
        self.conn().last_insert_rowid()
    }
}

#[derive(Debug, Clone)]
pub(crate) struct TaskOpts {
    pub notes: String,
    pub section: &'static str,
    pub frequency: &'static str,
    pub priority: i64,
    pub category_id: Option<Id>,
    pub display_order: i64,
    pub due_time: Option<&'static str>,
}
impl Default for TaskOpts {
    fn default() -> Self {
        Self {
            notes: String::new(),
            section: "daily",
            frequency: "daily",
            priority: 1,
            category_id: None,
            display_order: 0,
            due_time: None,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct OccB {
    pub task_id: Id,
    pub title: Option<String>,
    pub section: &'static str,
    pub frequency: &'static str,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub scheduled: NaiveDate,
    pub original_deadline: DateTime<Utc>,
    pub effective_deadline: DateTime<Utc>,
    pub actionable_until: DateTime<Utc>,
    pub deadline_day: NaiveDate,
    pub outcome: &'static str,
    pub completed_utc: Option<DateTime<Utc>>,
    pub completed_late: bool,
    pub skipped_utc: Option<DateTime<Utc>>,
    pub skip_reason: Option<String>,
    pub delay_count: i64,
    pub created_utc: DateTime<Utc>,
}

impl OccB {
    pub fn title(mut self, t: &str) -> Self {
        self.title = Some(t.into());
        self
    }
    /// Completed one hour before the deadline (on time).
    pub fn completed(self) -> Self {
        let t = self.effective_deadline - Duration::hours(1);
        self.completed_at(t)
    }
    /// Completed at `t`; late iff after the effective deadline.
    pub fn completed_at(mut self, t: DateTime<Utc>) -> Self {
        self.outcome = "completed";
        self.completed_utc = Some(t);
        self.completed_late = t > self.effective_deadline;
        self
    }
    /// Completed one hour after the deadline.
    pub fn completed_late(self) -> Self {
        let t = self.effective_deadline + Duration::hours(1);
        self.completed_at(t)
    }
    pub fn skipped(mut self, reason: Option<&str>) -> Self {
        self.outcome = "skipped";
        self.skipped_utc = Some(self.effective_deadline - Duration::hours(2));
        self.skip_reason = reason.map(Into::into);
        self
    }
    pub fn missed(mut self) -> Self {
        self.outcome = "missed";
        self
    }
    pub fn cancelled(mut self) -> Self {
        self.outcome = "cancelled";
        self
    }
    pub fn delays(mut self, n: i64) -> Self {
        self.delay_count = n;
        self
    }
    /// Move the effective deadline (a delay); actionable_until follows if it was earlier.
    pub fn effective_deadline(mut self, t: DateTime<Utc>) -> Self {
        self.effective_deadline = t;
        if self.actionable_until < t {
            self.actionable_until = t;
        }
        self
    }
    pub fn actionable_until(mut self, t: DateTime<Utc>) -> Self {
        self.actionable_until = t;
        self
    }
    pub fn deadline_day(mut self, d: NaiveDate) -> Self {
        self.deadline_day = d;
        self
    }
    pub fn created(mut self, t: DateTime<Utc>) -> Self {
        self.created_utc = t;
        self
    }
    pub fn period(mut self, section: &'static str, start: NaiveDate, end: NaiveDate) -> Self {
        self.section = section;
        self.period_start = start;
        self.period_end = end;
        self
    }

    pub fn insert(self, fx: &Fx) -> Id {
        self.insert_conn(fx.conn(), &fx.ctx, &fx.next_uuid())
    }

    pub fn insert_conn(self, conn: &Connection, ctx: &DayContext, uuid: &str) -> Id {
        let title = match self.title {
            Some(t) => t,
            None => conn
                .query_row(
                    "SELECT title FROM tasks WHERE id = ?1",
                    [self.task_id],
                    |r| r.get(0),
                )
                .unwrap(),
        };
        let rev: Option<Id> = conn
            .query_row(
                "SELECT max(id) FROM schedule_revisions WHERE task_id = ?1",
                [self.task_id],
                |r| r.get(0),
            )
            .unwrap();
        let completed_day = self.completed_utc.map(|t| fmt_date(ctx.date_of(t)));
        let mut st = conn.prepare_cached(
            "INSERT INTO occurrences(uuid, task_id, revision_id, title_snapshot, section, frequency, period_start, period_end,
               scheduled_date, timezone, original_deadline_utc, effective_deadline_utc, actionable_until_utc, deadline_day,
               outcome, completed_utc, completed_day, completed_late, skipped_utc, skip_reason, delay_count, created_utc)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)").unwrap();
        st.execute(params![
            uuid,
            self.task_id,
            rev,
            title,
            self.section,
            self.frequency,
            fmt_date(self.period_start),
            fmt_date(self.period_end),
            fmt_date(self.scheduled),
            ctx.tz.name(),
            fmt_utc(self.original_deadline),
            fmt_utc(self.effective_deadline),
            fmt_utc(self.actionable_until),
            fmt_date(self.deadline_day),
            self.outcome,
            self.completed_utc.map(fmt_utc),
            completed_day,
            self.completed_late,
            self.skipped_utc.map(fmt_utc),
            self.skip_reason,
            self.delay_count,
            fmt_utc(self.created_utc),
        ])
        .unwrap();
        conn.last_insert_rowid()
    }
}
