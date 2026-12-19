//! Reminder/notification planning. Delivery is done by the shell; dedup is recorded here.
use chrono::{DateTime, Duration, Utc};
use rusqlite::params;

use crate::db::Store;
use crate::error::CoreResult;
use crate::models::Id;
use crate::time::{fmt_date, fmt_utc, minutes_of, parse_hhmm, parse_utc};

use super::common::Env;

/// Reminders older than this are not shown any more (e.g. after the machine was off).
const REMINDER_GRACE_HOURS: i64 = 6;
/// Overdue notices are only sent for deadlines that passed within this window.
const OVERDUE_GRACE_HOURS: i64 = 24;

/// A notification that should be shown now. Text never contains notes, only the title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingNotification {
    /// "reminder" | "deadline" | "overdue" | "daily_summary"
    pub kind: &'static str,
    /// Occurrence uuid, or productivity date for daily_summary (dedup key with kind).
    pub target_key: String,
    pub occurrence_id: Option<crate::models::Id>,
    pub title: String,
    pub body: String,
}

impl Store {
    /// If `env.now` is inside the configured quiet hours, the instant they end.
    pub(crate) fn quiet_hours_end(&self, env: &Env) -> Option<DateTime<Utc>> {
        let n = &self.settings().notifications;
        if !n.quiet_hours {
            return None;
        }
        let (s, e) = (parse_hhmm(&n.quiet_start)?, parse_hhmm(&n.quiet_end)?);
        let (sm, em) = (minutes_of(s), minutes_of(e));
        if sm == em {
            return None;
        }
        let local = env.now.with_timezone(&env.ctx.tz).naive_local();
        let m = minutes_of(local.time());
        let inside = if sm < em {
            m >= sm && m < em
        } else {
            m >= sm || m < em
        };
        if !inside {
            return None;
        }
        let date = if m < em {
            local.date()
        } else {
            local.date() + Duration::days(1)
        };
        Some(env.ctx.resolve_local(date.and_time(e)))
    }

    /// Everything due now, ignoring quiet hours when `ignore_quiet`.
    pub(crate) fn collect_notifications(
        &self,
        env: &Env,
        ignore_quiet: bool,
    ) -> CoreResult<Vec<PendingNotification>> {
        let n = self.settings().notifications.clone();
        let mut out = Vec::new();
        if !n.enabled || (!ignore_quiet && self.quiet_hours_end(env).is_some()) {
            return Ok(out);
        }
        let now_s = fmt_utc(env.now);
        let tz = env.ctx.tz;
        let not_delivered =
            "NOT EXISTS (SELECT 1 FROM reminder_deliveries d WHERE d.kind = ?1 AND d.target_key = ";
        let query = |kind: &'static str,
                     sql: &str,
                     a: String,
                     b: String|
         -> CoreResult<Vec<(Id, String, String, String)>> {
            let mut st = self.conn.prepare_cached(sql)?;
            let rows = st.query_map(params![kind, a, b], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?;
            Ok(rows.collect::<Result<_, _>>()?)
        };
        const BASE: &str = "SELECT o.id, o.uuid, o.title_snapshot, o.effective_deadline_utc FROM occurrences o
            JOIN tasks t ON t.id = o.task_id WHERE o.outcome = 'pending' AND t.archived_utc IS NULL";

        if n.task_reminders {
            let since = fmt_utc(env.now - Duration::hours(REMINDER_GRACE_HOURS));
            let sql = format!("{BASE} AND o.reminder_utc IS NOT NULL AND o.reminder_utc <= ?2 AND o.reminder_utc > ?3 AND {not_delivered} o.uuid) ORDER BY o.reminder_utc");
            for (id, uuid, title, _) in query("reminder", &sql, now_s.clone(), since)? {
                out.push(PendingNotification {
                    kind: "reminder",
                    target_key: uuid,
                    occurrence_id: Some(id),
                    title,
                    body: "Reminder".into(),
                });
            }
        }
        if n.deadline_reminders {
            let until = fmt_utc(env.now + Duration::minutes(n.deadline_lead_minutes as i64));
            let sql = format!("{BASE} AND o.effective_deadline_utc > ?2 AND o.effective_deadline_utc <= ?3
                AND EXISTS (SELECT 1 FROM schedule_revisions r WHERE r.id = o.revision_id AND r.due_time IS NOT NULL)
                AND {not_delivered} o.uuid || ':' || o.effective_deadline_utc) ORDER BY o.effective_deadline_utc");
            for (id, uuid, title, dl) in query("deadline", &sql, now_s.clone(), until)? {
                let local = parse_utc(&dl)?.with_timezone(&tz).format("%H:%M");
                out.push(PendingNotification {
                    kind: "deadline",
                    target_key: format!("{uuid}:{dl}"),
                    occurrence_id: Some(id),
                    title,
                    body: format!("Due at {local}"),
                });
            }
        }
        if n.overdue_reminders {
            let since = fmt_utc(env.now - Duration::hours(OVERDUE_GRACE_HOURS));
            let sql = format!("{BASE} AND o.effective_deadline_utc <= ?2 AND o.effective_deadline_utc > ?3 AND {not_delivered} o.uuid || ':' || o.effective_deadline_utc) ORDER BY o.effective_deadline_utc");
            for (id, uuid, title, dl) in query("overdue", &sql, now_s.clone(), since)? {
                out.push(PendingNotification {
                    kind: "overdue",
                    target_key: format!("{uuid}:{dl}"),
                    occurrence_id: Some(id),
                    title,
                    body: "Overdue".into(),
                });
            }
        }
        if n.daily_summary {
            if let Some(t) = parse_hhmm(&n.daily_summary_time) {
                let key = fmt_date(env.today);
                let delivered: bool = self.conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM reminder_deliveries WHERE kind = 'daily_summary' AND target_key = ?1)", [&key], |r| r.get(0))?;
                if env.now >= env.ctx.at_time(env.today, t) && !delivered {
                    let (today_n, overdue_n): (u32, u32) = self.conn.query_row(
                        "SELECT
                           COALESCE(SUM(CASE WHEN o.period_start <= ?1 AND o.period_end > ?1 AND o.effective_deadline_utc > ?2 THEN 1 ELSE 0 END), 0),
                           COALESCE(SUM(CASE WHEN o.effective_deadline_utc <= ?2 THEN 1 ELSE 0 END), 0)
                         FROM occurrences o JOIN tasks t ON t.id = o.task_id WHERE o.outcome = 'pending' AND t.archived_utc IS NULL",
                        params![key, now_s], |r| Ok((r.get(0)?, r.get(1)?)))?;
                    if today_n + overdue_n > 0 {
                        let mut body = format!(
                            "{today_n} {} today",
                            if today_n == 1 { "task" } else { "tasks" }
                        );
                        if overdue_n > 0 {
                            body += &format!(", {overdue_n} overdue");
                        }
                        out.push(PendingNotification {
                            kind: "daily_summary",
                            target_key: key,
                            occurrence_id: None,
                            title: "Today".into(),
                            body,
                        });
                    }
                }
            }
        }
        Ok(out)
    }

    /// Notifications due now (respects enabled flags and quiet hours, excludes already delivered).
    pub fn due_notifications(&self) -> CoreResult<Vec<PendingNotification>> {
        let env = self.env();
        self.collect_notifications(&env, false)
    }

    /// Record delivery. Returns false if it had already been recorded (duplicate).
    pub fn record_notification(&self, n: &PendingNotification) -> CoreResult<bool> {
        let changed = self.conn.execute(
            "INSERT OR IGNORE INTO reminder_deliveries(occurrence_id, kind, target_key, delivered_utc) VALUES(?1, ?2, ?3, ?4)",
            params![n.occurrence_id, n.kind, n.target_key, fmt_utc(self.now())])?;
        Ok(changed == 1)
    }
}
