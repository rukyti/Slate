//! Reconciliation: generate due occurrences and resolve ended ones. Idempotent.
use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, OptionalExtension};
use serde_json::json;

use crate::db::Store;
use crate::error::CoreResult;
use crate::models::{EventKind, Id, MissedBehavior};
use crate::time::{fmt_date, fmt_utc, parse_hhmm, parse_utc};

use super::common::{generate_for_task, insert_event};

/// Meta key holding the productivity date seen by the previous reconcile.
const LAST_DAY_KEY: &str = "last_productivity_date";

/// Summary of one reconcile pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReconcileReport {
    pub created: u32,
    pub missed: u32,
    /// The productivity date changed since the previous reconcile.
    pub day_changed: bool,
}

impl Store {
    /// Bring the database up to date with "now": create every occurrence whose period has
    /// started (catching up after the app was closed, the machine slept, the clock or zone
    /// changed), then resolve ended occurrences according to the missed-task behaviour.
    /// Safe to call any number of times; never duplicates and never "un-misses".
    pub fn reconcile(&mut self) -> CoreResult<ReconcileReport> {
        let env = self.env();
        let behavior = self.settings().tasks.missed_behavior;
        let tx = self.conn.transaction()?;
        let mut report = ReconcileReport::default();

        let ids: Vec<Id> = {
            let mut st =
                tx.prepare("SELECT id FROM tasks WHERE archived_utc IS NULL ORDER BY id")?;
            let rows = st.query_map([], |r| r.get(0))?;
            rows.collect::<Result<_, _>>()?
        };
        for id in ids {
            report.created += generate_for_task(&tx, &env, id, None)?;
        }

        let now_s = fmt_utc(env.now);
        let filter = match behavior {
            MissedBehavior::MarkMissed => Some(""),
            // Recurring work is only given up once its next occurrence exists; one-off tasks wait.
            MissedBehavior::CarryForward => Some(
                " AND o.frequency != 'once' AND EXISTS (SELECT 1 FROM occurrences n
                WHERE n.task_id = o.task_id AND n.scheduled_date > o.scheduled_date)",
            ),
            MissedBehavior::KeepOverdue => None,
        };
        if let Some(extra) = filter {
            let ended: Vec<(Id, Id, String)> = {
                let mut st = tx.prepare(&format!(
                    "SELECT o.id, o.task_id, o.actionable_until_utc FROM occurrences o
                      WHERE o.outcome = 'pending' AND o.actionable_until_utc <= ?1{extra} ORDER BY o.scheduled_date"))?;
                let rows = st.query_map([&now_s], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
                rows.collect::<Result<_, _>>()?
            };
            for (id, task_id, until) in ended {
                tx.execute("UPDATE occurrences SET outcome = 'missed', resolved_utc = ?1 WHERE id = ?2 AND outcome = 'pending'", params![until, id])?;
                insert_event(
                    &tx,
                    task_id,
                    Some(id),
                    EventKind::Missed,
                    env.now,
                    json!({"behavior": behavior.as_str(), "actionableUntil": until}),
                )?;
                report.missed += 1;
            }
        }

        let today = fmt_date(env.today);
        let prev: Option<String> = tx
            .query_row(
                "SELECT value FROM meta WHERE key = ?1",
                [LAST_DAY_KEY],
                |r| r.get(0),
            )
            .optional()?;
        report.day_changed = prev.as_deref().is_some_and(|p| p != today);
        if prev.as_deref() != Some(today.as_str()) {
            tx.execute("INSERT INTO meta(key, value) VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![LAST_DAY_KEY, today])?;
        }
        tx.commit()?;
        if report.created > 0 || report.missed > 0 {
            self.mark_data_changed()?;
        }
        Ok(report)
    }

    /// Earliest future instant at which something visible changes (day boundary, deadline,
    /// actionable_until, reminder, daily summary). The scheduler sleeps until then.
    pub fn next_wakeup(&self) -> CoreResult<Option<DateTime<Utc>>> {
        let env = self.env();
        let now_s = fmt_utc(env.now);
        let mut cands: Vec<DateTime<Utc>> = vec![env.ctx.day_end(env.today)];
        let min_after = |sql: &str| -> CoreResult<Option<DateTime<Utc>>> {
            let v: Option<String> = self.conn.query_row(sql, [&now_s], |r| r.get(0))?;
            v.map(|s| parse_utc(&s)).transpose()
        };
        cands.extend(min_after("SELECT MIN(actionable_until_utc) FROM occurrences WHERE outcome = 'pending' AND actionable_until_utc > ?1")?);
        cands.extend(min_after("SELECT MIN(effective_deadline_utc) FROM occurrences WHERE outcome = 'pending' AND effective_deadline_utc > ?1")?);

        let n = self.settings().notifications.clone();
        if n.enabled {
            if n.task_reminders {
                cands.extend(min_after("SELECT MIN(reminder_utc) FROM occurrences WHERE outcome = 'pending' AND reminder_utc > ?1")?);
            }
            if n.deadline_reminders {
                let lead = Duration::minutes(n.deadline_lead_minutes as i64);
                let mut st = self.conn.prepare_cached(
                    "SELECT o.effective_deadline_utc FROM occurrences o JOIN schedule_revisions r ON r.id = o.revision_id
                      WHERE o.outcome = 'pending' AND r.due_time IS NOT NULL AND o.effective_deadline_utc > ?1")?;
                let rows = st.query_map([&now_s], |r| r.get::<_, String>(0))?;
                for s in rows {
                    let t = parse_utc(&s?)? - lead;
                    if t > env.now {
                        cands.push(t);
                    }
                }
            }
            if n.daily_summary {
                if let Some(t) = parse_hhmm(&n.daily_summary_time) {
                    let today_at = env.ctx.at_time(env.today, t);
                    cands.push(if today_at > env.now {
                        today_at
                    } else {
                        env.ctx.at_time(env.today + Duration::days(1), t)
                    });
                }
            }
            if let Some(end) = self.quiet_hours_end(&env) {
                if !self.collect_notifications(&env, true)?.is_empty() {
                    cands.push(end);
                }
            }
        }
        Ok(cands.into_iter().filter(|t| *t > env.now).min())
    }
}
