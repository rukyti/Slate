//! Task detail panel: definition, schedule revisions, current occurrence, history, events.
use rusqlite::{params, OptionalExtension};

use super::common::Now;
use super::events;
use crate::db::Store;
use crate::engine::rows::{map_occurrence, OCC_SELECT};
use crate::error::CoreResult;
use crate::models::*;
use crate::time::fmt_date;

/// History rows returned with the detail (more via `query_library` with `task_id`).
pub(super) const HISTORY_PAGE: u32 = 25;
pub(super) const EVENT_LIMIT: u32 = 200;

pub(super) fn task_detail(store: &Store, id: Id) -> CoreResult<TaskDetail> {
    // Engine-owned: NotFound for unknown ids comes from here.
    let task = store.get_task(id)?;
    let revisions = store.schedule_revisions(id)?;
    let next_scheduled_date = store.next_scheduled_date(id)?;
    let h = history_parts(store, id)?;
    Ok(TaskDetail {
        task,
        revisions,
        next_scheduled_date,
        current: h.current,
        history: h.history,
        history_total: h.history_total,
        events: h.events,
    })
}

/// The occurrence/event part of the detail (no engine calls; tested without the engine).
pub(super) struct HistoryParts {
    pub current: Option<Occurrence>,
    pub history: Vec<Occurrence>,
    pub history_total: u64,
    pub events: Vec<ActivityEvent>,
}

pub(super) fn history_parts(store: &Store, id: Id) -> CoreResult<HistoryParts> {
    let n = Now::of(store);
    let today = fmt_date(n.today);

    // All three queries are served by idx_occ_task (task_id, scheduled_date).
    let current = {
        let sql = format!(
            "{OCC_SELECT} WHERE o.task_id = ?1 AND o.outcome <> 'cancelled'
               AND ((o.period_start <= ?2 AND o.period_end > ?2) OR (o.outcome = 'pending' AND o.actionable_until_utc > ?3))
             ORDER BY o.scheduled_date DESC, o.id DESC LIMIT 1"
        );
        store
            .conn
            .prepare_cached(&sql)?
            .query_row(params![id, today, n.now_s()], |r| {
                map_occurrence(r, n.now, n.today)
            })
            .optional()?
    };
    let history = {
        let sql = format!(
            "{OCC_SELECT} WHERE o.task_id = ?1 AND o.outcome <> 'cancelled' ORDER BY o.scheduled_date DESC, o.id DESC LIMIT ?2"
        );
        let mut st = store.conn.prepare_cached(&sql)?;
        let rows = st.query_map(params![id, HISTORY_PAGE], |r| {
            map_occurrence(r, n.now, n.today)
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let history_total: i64 = store
        .conn
        .prepare_cached(
            "SELECT COUNT(*) FROM occurrences WHERE task_id = ?1 AND outcome <> 'cancelled'",
        )?
        .query_row([id], |r| r.get(0))?;
    let events = events::for_task(store, id, EVENT_LIMIT)?;
    Ok(HistoryParts {
        current,
        history,
        history_total: history_total as u64,
        events,
    })
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::super::test_support::Fx;
    use super::*;

    #[test]

    fn detail_current_history_and_events() {
        let fx = Fx::new();
        let t = fx.task("Gym");
        let other = fx.task("Other");
        for i in 1..=30 {
            fx.occ(t, fx.d(-i)).completed().insert(&fx);
        }
        fx.occ(t, fx.d(-31)).cancelled().insert(&fx);
        let cur = fx.occ(t, fx.today).insert(&fx);
        fx.occ(other, fx.today).insert(&fx);
        for i in 0..210 {
            fx.event(t, None, "edited", fx.now - Duration::minutes(i), "{}");
        }
        fx.event(other, None, "edited", fx.now, "{}");

        let d = fx.store.task_detail(t).unwrap();
        assert_eq!(d.task.id, t);
        assert_eq!(d.current.as_ref().map(|o| o.id), Some(cur));
        assert_eq!(d.history.len(), 25);
        assert_eq!(d.history_total, 31, "cancelled excluded");
        assert_eq!(d.history[0].scheduled_date, fx.today, "newest first");
        assert_eq!(d.history[24].scheduled_date, fx.d(-24));
        assert_eq!(d.events.len(), 200);
        assert!(d.events.iter().all(|e| e.task_id == t));
        assert!(
            d.events.windows(2).all(|w| w[0].at_utc >= w[1].at_utc),
            "newest first"
        );
    }

    #[test]

    fn detail_current_prefers_actionable_delayed_occurrence() {
        let fx = Fx::new();
        let t = fx.task_with(
            "Report",
            super::super::test_support::TaskOpts {
                section: "weekly",
                frequency: "weekly",
                ..Default::default()
            },
        );
        // Last week's occurrence delayed into this week and still pending; no occurrence for this week yet.
        let lw = fx.ctx.week_start_of(fx.today) - Duration::days(7);
        let o = fx
            .occ(t, lw)
            .period("weekly", lw, lw + Duration::days(7))
            .delays(1)
            .effective_deadline(fx.now + Duration::hours(5))
            .insert(&fx);
        let d = fx.store.task_detail(t).unwrap();
        assert_eq!(d.current.map(|o| o.id), Some(o));

        let fx = Fx::new();
        let t = fx.task("Old");
        fx.occ(t, fx.d(-5)).completed().insert(&fx);
        assert!(
            fx.store.task_detail(t).unwrap().current.is_none(),
            "nothing current for a finished past occurrence"
        );
    }

    #[test]
    fn history_parts_without_engine() {
        let fx = Fx::new();
        let t = fx.task("Gym");
        let other = fx.task("Other");
        for i in 1..=30 {
            fx.occ(t, fx.d(-i)).completed().insert(&fx);
        }
        fx.occ(t, fx.d(-31)).cancelled().insert(&fx);
        let cur = fx.occ(t, fx.today).insert(&fx);
        fx.occ(other, fx.today).insert(&fx);
        for i in 0..210 {
            fx.event(t, None, "edited", fx.now - Duration::minutes(i), "{}");
        }
        fx.event(other, None, "edited", fx.now, "{}");
        let h = history_parts(&fx.store, t).unwrap();
        assert_eq!(h.current.as_ref().map(|o| o.id), Some(cur));
        assert_eq!(
            (h.history.len(), h.history_total, h.events.len()),
            (25, 31, 200)
        );
        assert_eq!(h.history[0].scheduled_date, fx.today);
        assert!(h.events.iter().all(|e| e.task_id == t));

        let lw = fx.ctx.week_start_of(fx.today) - Duration::days(7);
        let w = fx.task("Weekly");
        let o = fx
            .occ(w, lw)
            .period("weekly", lw, lw + Duration::days(7))
            .delays(1)
            .effective_deadline(fx.now + Duration::hours(5))
            .insert(&fx);
        assert_eq!(
            history_parts(&fx.store, w).unwrap().current.map(|o| o.id),
            Some(o)
        );
        let old = fx.task("Old");
        fx.occ(old, fx.d(-5)).completed().insert(&fx);
        assert!(history_parts(&fx.store, old).unwrap().current.is_none());
    }

    #[test]

    fn detail_unknown_task_is_not_found() {
        let fx = Fx::new();
        assert_eq!(fx.store.task_detail(9999).unwrap_err().code(), "not_found");
    }
}
