//! Helpers shared by the reporting queries.
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::params;

use crate::db::Store;
use crate::error::CoreResult;
use crate::models::DayStat;
use crate::time::{fmt_date, fmt_utc, parse_date, DayContext};

/// Snapshot of "now" used consistently through one query.
#[derive(Debug, Clone, Copy)]
pub(super) struct Now {
    pub ctx: DayContext,
    pub now: DateTime<Utc>,
    /// Current productivity date.
    pub today: NaiveDate,
}

impl Now {
    pub fn of(store: &Store) -> Self {
        let ctx = store.ctx();
        let now = store.now();
        Self {
            ctx,
            now,
            today: ctx.date_of(now),
        }
    }
    pub fn now_s(&self) -> String {
        fmt_utc(self.now)
    }
}

/// completed / eligible * 100; `None` when nothing was eligible.
pub(super) fn rate(completed: u32, eligible: u32) -> Option<f64> {
    if eligible == 0 {
        None
    } else {
        Some(completed as f64 * 100.0 / eligible as f64)
    }
}

/// One day of scheduled performance plus the count of pending occurrences that are still
/// actionable (`actionable_until > now`), which `DayStat` does not carry.
#[derive(Debug, Clone)]
pub(super) struct DayAgg {
    pub stat: DayStat,
    pub open_pending: u32,
}

/// Per-scheduled-day aggregation. Cancelled occurrences are excluded everywhere.
/// Served by `idx_occ_scheduled` (range seek on scheduled_date).
pub(super) const DAY_AGG_SQL: &str = "SELECT scheduled_date, COUNT(*),
    SUM(outcome = 'completed'),
    SUM(outcome = 'completed' AND completed_late = 1),
    SUM(outcome = 'missed'),
    SUM(outcome = 'skipped'),
    SUM(delay_count > 0),
    SUM(outcome = 'pending'),
    SUM(outcome = 'pending' AND actionable_until_utc > ?3)
  FROM occurrences
  WHERE scheduled_date BETWEEN ?1 AND ?2 AND outcome <> 'cancelled'
  GROUP BY scheduled_date
  ORDER BY scheduled_date";

/// Sparse per-day aggregates for `[from, to]` (only days with at least one occurrence).
pub(super) fn day_aggs(
    store: &Store,
    n: &Now,
    from: NaiveDate,
    to: NaiveDate,
) -> CoreResult<Vec<DayAgg>> {
    let mut st = store.conn.prepare_cached(DAY_AGG_SQL)?;
    let rows = st.query_map(params![fmt_date(from), fmt_date(to), n.now_s()], |r| {
        let date_s: String = r.get(0)?;
        let date = parse_date(&date_s).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?;
        let g = |i: usize| -> rusqlite::Result<u32> {
            Ok(r.get::<_, Option<i64>>(i)?.unwrap_or(0) as u32)
        };
        let mut stat = DayStat {
            date,
            scheduled: g(1)?,
            completed: g(2)?,
            completed_late: g(3)?,
            missed: g(4)?,
            skipped: g(5)?,
            delayed: g(6)?,
            pending: g(7)?,
            rate: None,
            provisional: false,
        };
        finish(&mut stat, n.today);
        Ok(DayAgg {
            stat,
            open_pending: g(8)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Fill in derived fields of a day stat.
pub(super) fn finish(s: &mut DayStat, today: NaiveDate) {
    s.rate = rate(s.completed, s.scheduled);
    s.provisional = s.date >= today || s.pending > 0;
}

/// Empty stat for a day with nothing scheduled.
pub(super) fn empty_day(date: NaiveDate, today: NaiveDate) -> DayStat {
    let mut s = DayStat {
        date,
        ..Default::default()
    };
    finish(&mut s, today);
    s
}

/// Dense list: one `DayStat` per date in `[from, to]`, zero-filled where nothing was scheduled.
/// `sparse` must be sorted by date (as `day_aggs` returns it).
pub(super) fn dense_days(
    from: NaiveDate,
    to: NaiveDate,
    sparse: &[DayAgg],
    today: NaiveDate,
) -> Vec<DayStat> {
    let len = (to - from).num_days().max(-1) + 1;
    let mut out = Vec::with_capacity(len as usize);
    let mut it = sparse
        .iter()
        .filter(|a| a.stat.date >= from && a.stat.date <= to)
        .peekable();
    let mut d = from;
    while d <= to {
        match it.peek() {
            Some(a) if a.stat.date == d => {
                out.push(a.stat.clone());
                it.next();
            }
            _ => out.push(empty_day(d, today)),
        }
        d += Duration::days(1);
    }
    out
}

/// Dense per-day stats for `[from, to]` straight from the database.
pub(super) fn day_stats(
    store: &Store,
    n: &Now,
    from: NaiveDate,
    to: NaiveDate,
) -> CoreResult<Vec<DayStat>> {
    let sparse = day_aggs(store, n, from, to)?;
    Ok(dense_days(from, to, &sparse, n.today))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_maths() {
        assert_eq!(rate(0, 0), None);
        assert_eq!(rate(1, 4), Some(25.0));
        assert_eq!(rate(3, 3), Some(100.0));
    }

    #[test]
    fn dense_fills_gaps() {
        let d = |s: &str| parse_date(s).unwrap();
        let mut s = DayStat {
            date: d("2026-01-02"),
            scheduled: 2,
            completed: 1,
            ..Default::default()
        };
        finish(&mut s, d("2026-01-10"));
        let v = dense_days(
            d("2026-01-01"),
            d("2026-01-03"),
            &[DayAgg {
                stat: s,
                open_pending: 0,
            }],
            d("2026-01-10"),
        );
        assert_eq!(v.len(), 3);
        assert_eq!(v[0].scheduled, 0);
        assert_eq!(v[0].rate, None);
        assert_eq!(v[1].rate, Some(50.0));
        assert!(!v[2].provisional);
    }
}
