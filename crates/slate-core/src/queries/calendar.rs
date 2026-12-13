//! Monthly calendar and per-day detail. Days are productivity days (reset-time aware).
use chrono::NaiveDate;
use rusqlite::params;

use super::common::{day_stats, empty_day, Now};
use crate::db::Store;
use crate::engine::rows::{map_occurrence, OCC_SELECT};
use crate::error::{CoreError, CoreResult};
use crate::models::*;
use crate::time::{fmt_date, last_day_of_month};

pub(super) fn month(store: &Store, year: i32, month: u32) -> CoreResult<CalendarMonth> {
    if !(1..=12).contains(&month) {
        return Err(CoreError::invalid("month must be 1-12"));
    }
    if !(1970..=9999).contains(&year) {
        return Err(CoreError::invalid("year must be 1970-9999"));
    }
    let first = NaiveDate::from_ymd_opt(year, month, 1)
        .ok_or_else(|| CoreError::invalid("invalid month"))?;
    let last = last_day_of_month(first);
    let n = Now::of(store);
    Ok(CalendarMonth {
        year,
        month,
        today: n.today,
        days: day_stats(store, &n, first, last)?,
    })
}

pub(super) fn day_detail(store: &Store, date: NaiveDate) -> CoreResult<DayDetail> {
    let n = Now::of(store);
    let d = fmt_date(date);
    let occurrences = {
        // idx_occ_scheduled (equality seek).
        let sql = format!(
            "{OCC_SELECT} WHERE o.scheduled_date = ?1 AND o.outcome <> 'cancelled'
             ORDER BY CASE o.section WHEN 'daily' THEN 0 WHEN 'weekly' THEN 1 ELSE 2 END, t.display_order, o.id"
        );
        let mut st = store.conn.prepare_cached(&sql)?;
        let rows = st.query_map(params![d], |r| map_occurrence(r, n.now, n.today))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let completed_that_day = {
        // idx_occ_completed_day (equality seek).
        let sql = format!("{OCC_SELECT} WHERE o.completed_day = ?1 AND +o.outcome = 'completed' ORDER BY o.completed_utc, o.id");
        let mut st = store.conn.prepare_cached(&sql)?;
        let rows = st.query_map(params![d], |r| map_occurrence(r, n.now, n.today))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let stat = day_stats(store, &n, date, date)?
        .pop()
        .unwrap_or_else(|| empty_day(date, n.today));
    Ok(DayDetail {
        commitments: store.commitments_on(date)?,
        date,
        stat,
        occurrences,
        completed_that_day,
    })
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::super::test_support::{date, Fx};

    #[test]
    fn month_lengths_and_validation() {
        let fx = Fx::new();
        let len = |y, m| fx.store.calendar_month(y, m).unwrap().days.len();
        assert_eq!(len(2028, 2), 29, "leap year");
        assert_eq!(len(2027, 2), 28);
        assert_eq!(len(2000, 2), 29, "divisible by 400");
        assert_eq!(len(2100, 2), 28, "divisible by 100");
        assert_eq!(len(2026, 4), 30);
        assert_eq!(len(2026, 12), 31);
        for (y, m) in [(2026, 0), (2026, 13), (1969, 5), (10000, 1)] {
            assert_eq!(fx.store.calendar_month(y, m).unwrap_err().code(), "invalid");
        }
        let c = fx.store.calendar_month(2026, 12).unwrap();
        assert_eq!(c.today, fx.today);
        assert_eq!(c.days[0].date, date("2026-12-01"));
        assert_eq!(c.days[30].date, date("2026-12-31"));
        assert!(c
            .days
            .windows(2)
            .all(|w| w[1].date - w[0].date == Duration::days(1)));
    }

    #[test]
    fn month_day_stats() {
        let fx = Fx::new();
        let a = fx.task("a");
        let b = fx.task("b");
        fx.occ(a, date("2026-12-10")).completed().insert(&fx);
        fx.occ(b, date("2026-12-10")).missed().insert(&fx);
        fx.occ(a, date("2026-11-30")).completed().insert(&fx); // other month
        fx.occ(a, fx.today).insert(&fx);
        let c = fx.store.calendar_month(2026, 12).unwrap();
        let d10 = &c.days[9];
        assert_eq!(
            (
                d10.scheduled,
                d10.completed,
                d10.missed,
                d10.rate,
                d10.provisional
            ),
            (2, 1, 1, Some(50.0), false)
        );
        assert_eq!(c.days.iter().map(|d| d.scheduled).sum::<u32>(), 3);
        let t = &c.days[11];
        assert_eq!((t.pending, t.rate, t.provisional), (1, Some(0.0), true));
        assert!(
            c.days[20].provisional && c.days[20].rate.is_none(),
            "future days are provisional, no rate"
        );
    }

    #[test]
    fn day_detail_lists_scheduled_and_completed() {
        let fx = Fx::new();
        let a = fx.task("a");
        let b = fx.task("b");
        let c = fx.task("c");
        let y = fx.d(-1);
        fx.occ(a, y).title("a-done").completed().insert(&fx);
        fx.occ(b, y)
            .title("b-skip")
            .skipped(Some("away"))
            .insert(&fx);
        fx.occ(c, y).title("c-cancel").cancelled().insert(&fx);
        // Scheduled two days earlier, delayed and completed yesterday.
        fx.occ(b, fx.d(-3))
            .title("b-old")
            .delays(1)
            .effective_deadline(fx.ctx.day_end(y))
            .completed_at(fx.ctx.day_start(y) + Duration::hours(10))
            .insert(&fx);
        // Unrelated pending occurrence on another day.
        fx.occ(c, fx.d(-2)).title("c-other").insert(&fx);

        let dd = fx.store.day_detail(y).unwrap();
        assert_eq!(dd.date, y);
        let titles: Vec<_> = dd.occurrences.iter().map(|o| o.title.as_str()).collect();
        assert_eq!(titles, vec!["a-done", "b-skip"]);
        let done: Vec<_> = dd
            .completed_that_day
            .iter()
            .map(|o| o.title.as_str())
            .collect();
        assert_eq!(done, vec!["b-old", "a-done"], "ordered by completion time");
        assert_eq!(
            (
                dd.stat.scheduled,
                dd.stat.completed,
                dd.stat.skipped,
                dd.stat.rate
            ),
            (2, 1, 1, Some(50.0))
        );
        assert_eq!(dd.occurrences[1].skip_reason.as_deref(), Some("away"));

        let empty = fx.store.day_detail(fx.d(-50)).unwrap();
        assert!(empty.occurrences.is_empty() && empty.completed_that_day.is_empty());
        assert_eq!(empty.stat.scheduled, 0);
        assert_eq!(empty.stat.rate, None);
    }
}
