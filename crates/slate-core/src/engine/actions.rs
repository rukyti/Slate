//! Occurrence actions. Every action appends an activity event; nothing overwrites history.
use chrono::{DateTime, Duration, NaiveDate, Timelike, Utc};
use rusqlite::params;
use serde_json::json;

use crate::db::Store;
use crate::error::{CoreError, CoreResult};
use crate::models::*;
use crate::time::{fmt_date, fmt_utc, parse_hhmm, parse_utc};

use super::common::{insert_event, load_occ_core, Env, OccCore};
use super::recurrence::{deadline_day_of, deadline_on};
use super::rows::{map_occurrence, OCC_SELECT};

/// Longest allowed custom delay.
const MAX_DELAY_DAYS: i64 = 730;
const MAX_REASON: usize = 500;

fn clean_text(s: Option<String>, what: &str) -> CoreResult<Option<String>> {
    let s = s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if s.as_ref().is_some_and(|s| s.chars().count() > MAX_REASON) {
        return Err(CoreError::invalid(format!(
            "{what} must be at most {MAX_REASON} characters"
        )));
    }
    Ok(s)
}

fn require(occ: &OccCore, outcome: Outcome, action: &str) -> CoreResult<()> {
    if occ.outcome != outcome.as_str() {
        return Err(CoreError::Conflict(format!(
            "cannot {action}: occurrence is {}",
            occ.outcome
        )));
    }
    Ok(())
}

fn choice_name(c: &DelayChoice) -> &'static str {
    match c {
        DelayChoice::OneHour => "one_hour",
        DelayChoice::ThreeHours => "three_hours",
        DelayChoice::Tomorrow => "tomorrow",
        DelayChoice::NextWeek => "next_week",
        DelayChoice::Custom { .. } => "custom",
    }
}

/// New effective deadline for a delay choice. Never earlier than (or equal to) the current one.
pub(crate) fn delay_target(
    env: &Env,
    occ: &OccCore,
    choice: &DelayChoice,
) -> CoreResult<DateTime<Utc>> {
    let due = occ.due_time.as_deref().and_then(parse_hhmm);
    let target = match choice {
        DelayChoice::OneHour => env.now + Duration::hours(1),
        DelayChoice::ThreeHours => env.now + Duration::hours(3),
        DelayChoice::Tomorrow => deadline_on(&env.ctx, env.today + Duration::days(1), due),
        DelayChoice::NextWeek => deadline_on(
            &env.ctx,
            deadline_day_of(&env.ctx, occ.effective_deadline) + Duration::days(7),
            due,
        ),
        DelayChoice::Custom { until_utc } => {
            if *until_utc <= env.now {
                return Err(CoreError::invalid("the new deadline must be in the future"));
            }
            if *until_utc > env.now + Duration::days(MAX_DELAY_DAYS) {
                return Err(CoreError::invalid("a delay can be at most two years"));
            }
            *until_utc
        }
    };
    // Stored with second precision.
    let target = target.with_nanosecond(0).unwrap_or(target);
    if target <= occ.effective_deadline {
        return Err(CoreError::invalid(
            "the task is already due later than that",
        ));
    }
    Ok(target)
}

/// Reopened occurrences stay actionable at least until the end of today, so reconcile does not miss them.
fn reopened_until(env: &Env, occ: &OccCore) -> String {
    fmt_utc(occ.actionable_until.max(env.ctx.day_end(env.today)))
}

impl Store {
    pub fn get_occurrence(&self, id: Id) -> CoreResult<Occurrence> {
        let env = self.env();
        self.conn
            .query_row(&format!("{OCC_SELECT} WHERE o.id = ?1"), [id], |r| {
                map_occurrence(r, env.now, env.today)
            })
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => CoreError::not_found("occurrence"),
                e => e.into(),
            })
    }

    pub fn complete_occurrence(&mut self, id: Id) -> CoreResult<Occurrence> {
        let env = self.env();
        let tx = self.conn.transaction()?;
        let occ = load_occ_core(&tx, id)?;
        require(&occ, Outcome::Pending, "complete")?;
        let late = env.now > occ.effective_deadline;
        let now = fmt_utc(env.now);
        tx.execute(
            "UPDATE occurrences SET outcome = 'completed', completed_utc = ?1, completed_day = ?2, completed_late = ?3, resolved_utc = ?1 WHERE id = ?4",
            params![now, fmt_date(env.today), late, id])?;
        insert_event(
            &tx,
            occ.task_id,
            Some(id),
            EventKind::Completed,
            env.now,
            json!({"late": late, "day": fmt_date(env.today)}),
        )?;
        tx.commit()?;
        self.mark_data_changed()?;
        self.get_occurrence(id)
    }

    pub fn uncomplete_occurrence(&mut self, id: Id) -> CoreResult<Occurrence> {
        let env = self.env();
        let tx = self.conn.transaction()?;
        let occ = load_occ_core(&tx, id)?;
        require(&occ, Outcome::Completed, "uncomplete")?;
        tx.execute(
            "UPDATE occurrences SET outcome = 'pending', completed_utc = NULL, completed_day = NULL, completed_late = 0, resolved_utc = NULL, actionable_until_utc = ?2 WHERE id = ?1",
            params![id, reopened_until(&env, &occ)])?;
        insert_event(
            &tx,
            occ.task_id,
            Some(id),
            EventKind::Uncompleted,
            env.now,
            json!({"completedUtc": occ.completed_utc.map(fmt_utc)}),
        )?;
        tx.commit()?;
        self.mark_data_changed()?;
        self.get_occurrence(id)
    }

    pub fn skip_occurrence(&mut self, id: Id, reason: Option<String>) -> CoreResult<Occurrence> {
        let env = self.env();
        let reason = clean_text(reason, "skip reason")?;
        let tx = self.conn.transaction()?;
        let occ = load_occ_core(&tx, id)?;
        require(&occ, Outcome::Pending, "skip")?;
        tx.execute("UPDATE occurrences SET outcome = 'skipped', skipped_utc = ?1, skip_reason = ?2, resolved_utc = ?1 WHERE id = ?3",
            params![fmt_utc(env.now), reason, id])?;
        insert_event(
            &tx,
            occ.task_id,
            Some(id),
            EventKind::Skipped,
            env.now,
            json!({"reason": reason}),
        )?;
        tx.commit()?;
        self.mark_data_changed()?;
        self.get_occurrence(id)
    }

    pub fn unskip_occurrence(&mut self, id: Id) -> CoreResult<Occurrence> {
        let env = self.env();
        let tx = self.conn.transaction()?;
        let occ = load_occ_core(&tx, id)?;
        require(&occ, Outcome::Skipped, "unskip")?;
        tx.execute("UPDATE occurrences SET outcome = 'pending', skipped_utc = NULL, skip_reason = NULL, resolved_utc = NULL, actionable_until_utc = ?2 WHERE id = ?1",
            params![id, reopened_until(&env, &occ)])?;
        insert_event(
            &tx,
            occ.task_id,
            Some(id),
            EventKind::Unskipped,
            env.now,
            json!({}),
        )?;
        tx.commit()?;
        self.mark_data_changed()?;
        self.get_occurrence(id)
    }

    pub fn delay_occurrence(
        &mut self,
        id: Id,
        choice: DelayChoice,
        note: Option<String>,
    ) -> CoreResult<Occurrence> {
        let env = self.env();
        let note = clean_text(note, "delay note")?;
        let tx = self.conn.transaction()?;
        let occ = load_occ_core(&tx, id)?;
        require(&occ, Outcome::Pending, "delay")?;
        let target = delay_target(&env, &occ, &choice)?;
        let au = occ
            .actionable_until
            .max(env.ctx.day_end(deadline_day_of(&env.ctx, target)));
        tx.execute(
            "UPDATE occurrences SET effective_deadline_utc = ?1, actionable_until_utc = ?2, delay_count = delay_count + 1 WHERE id = ?3",
            params![fmt_utc(target), fmt_utc(au), id])?;
        insert_event(
            &tx,
            occ.task_id,
            Some(id),
            EventKind::Delayed,
            env.now,
            json!({
                "from": fmt_utc(occ.effective_deadline), "to": fmt_utc(target), "choice": choice_name(&choice),
                "note": note, "prevActionableUntil": fmt_utc(occ.actionable_until),
            }),
        )?;
        tx.commit()?;
        self.mark_data_changed()?;
        self.get_occurrence(id)
    }

    pub fn undo_delay(&mut self, id: Id) -> CoreResult<Occurrence> {
        let env = self.env();
        let tx = self.conn.transaction()?;
        let occ = load_occ_core(&tx, id)?;
        require(&occ, Outcome::Pending, "undo the delay")?;
        let events: Vec<(Id, String, String)> = {
            let mut st = tx.prepare("SELECT id, kind, payload FROM activity_events WHERE occurrence_id = ?1 AND kind IN ('delayed', 'delay_undone') ORDER BY id DESC")?;
            let rows = st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        let mut undone = Vec::new();
        let mut target: Option<(Id, serde_json::Value)> = None;
        for (eid, kind, payload) in events {
            let v: serde_json::Value = serde_json::from_str(&payload).unwrap_or_default();
            if kind == "delay_undone" {
                if let Some(e) = v.get("eventId").and_then(|x| x.as_i64()) {
                    undone.push(e);
                }
            } else if !undone.contains(&eid) {
                target = Some((eid, v));
                break;
            }
        }
        let (eid, v) = target.ok_or_else(|| CoreError::Conflict("no delay to undo".into()))?;
        let field = |k: &str| -> CoreResult<DateTime<Utc>> {
            parse_utc(
                v.get(k)
                    .and_then(|x| x.as_str())
                    .ok_or_else(|| CoreError::Format("delay event is incomplete".into()))?,
            )
        };
        let from = field("from")?;
        let prev_au = field("prevActionableUntil")?;
        tx.execute(
            "UPDATE occurrences SET effective_deadline_utc = ?1, actionable_until_utc = ?2, delay_count = MAX(delay_count - 1, 0) WHERE id = ?3",
            params![fmt_utc(from), fmt_utc(prev_au), id])?;
        insert_event(
            &tx,
            occ.task_id,
            Some(id),
            EventKind::DelayUndone,
            env.now,
            json!({"eventId": eid, "from": fmt_utc(occ.effective_deadline), "to": fmt_utc(from)}),
        )?;
        tx.commit()?;
        self.mark_data_changed()?;
        self.get_occurrence(id)
    }

    /// Explicit history correction from the master window.
    ///
    /// Setting `Completed` records the occurrence as done on time (the user is asserting what
    /// happened): completion time = min(now, deadline - 1s). Any other target clears the
    /// completion. `Cancelled` is reserved for archiving and cannot be set here.
    pub fn correct_occurrence(&mut self, id: Id, outcome: Outcome) -> CoreResult<Occurrence> {
        if outcome == Outcome::Cancelled {
            return Err(CoreError::invalid("cancelled cannot be set manually"));
        }
        let env = self.env();
        let tx = self.conn.transaction()?;
        let occ = load_occ_core(&tx, id)?;
        if occ.outcome == outcome.as_str() {
            drop(tx);
            return self.get_occurrence(id);
        }
        let at_before = |limit: DateTime<Utc>| env.now.min(limit - Duration::seconds(1));
        match outcome {
            Outcome::Pending => {
                tx.execute("UPDATE occurrences SET outcome = 'pending', completed_utc = NULL, completed_day = NULL, completed_late = 0,
                    skipped_utc = NULL, skip_reason = NULL, resolved_utc = NULL, actionable_until_utc = ?2 WHERE id = ?1",
                    params![id, reopened_until(&env, &occ)])?;
            }
            Outcome::Completed => {
                let at = occ
                    .completed_utc
                    .unwrap_or_else(|| at_before(occ.effective_deadline));
                let late = at > occ.effective_deadline;
                let day: NaiveDate = env.ctx.date_of(at);
                tx.execute("UPDATE occurrences SET outcome = 'completed', completed_utc = ?1, completed_day = ?2, completed_late = ?3,
                    skipped_utc = NULL, skip_reason = NULL, resolved_utc = ?1 WHERE id = ?4", params![fmt_utc(at), fmt_date(day), late, id])?;
            }
            Outcome::Skipped => {
                let at = fmt_utc(at_before(occ.actionable_until));
                tx.execute("UPDATE occurrences SET outcome = 'skipped', completed_utc = NULL, completed_day = NULL, completed_late = 0,
                    skipped_utc = ?1, resolved_utc = ?1 WHERE id = ?2", params![at, id])?;
            }
            Outcome::Missed => {
                let at = fmt_utc(env.now.min(occ.actionable_until));
                tx.execute("UPDATE occurrences SET outcome = 'missed', completed_utc = NULL, completed_day = NULL, completed_late = 0,
                    skipped_utc = NULL, skip_reason = NULL, resolved_utc = ?1 WHERE id = ?2", params![at, id])?;
            }
            Outcome::Cancelled => unreachable!(),
        }
        insert_event(
            &tx,
            occ.task_id,
            Some(id),
            EventKind::Corrected,
            env.now,
            json!({"from": occ.outcome, "to": outcome.as_str()}),
        )?;
        tx.commit()?;
        self.mark_data_changed()?;
        self.get_occurrence(id)
    }
}
