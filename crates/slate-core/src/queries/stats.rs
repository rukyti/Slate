//! Overview statistics, streaks and heatmap. Definitions: docs/STATISTICS.md.
use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::params;

use super::common::{day_aggs, day_stats, dense_days, rate, DayAgg, Now};
use super::events;
use crate::db::Store;
use crate::error::{CoreError, CoreResult};
use crate::models::*;
use crate::time::{fmt_date, fmt_utc, last_day_of_month, month_start, parse_date};

/// Longest accepted custom range, in days (inclusive count).
pub(super) const MAX_RANGE_DAYS: i64 = 3660;
/// `daily` / `activity` series cover at most this many most-recent days of the range.
pub(super) const MAX_DAILY_POINTS: i64 = 366;
const RECENT_EVENTS: u32 = 20;
const HEATMAP_MIN: u32 = 7;
const HEATMAP_MAX: u32 = 731;

pub(super) fn resolve_range(store: &Store, r: &StatsRange) -> CoreResult<(NaiveDate, NaiveDate)> {
    range_for(&Now::of(store), r)
}

fn range_for(n: &Now, r: &StatsRange) -> CoreResult<(NaiveDate, NaiveDate)> {
    let t = n.today;
    let days = Duration::days;
    Ok(match r.preset {
        RangePreset::Today => (t, t),
        RangePreset::Yesterday => (t - days(1), t - days(1)),
        RangePreset::Last7Days => (t - days(6), t),
        RangePreset::Last30Days => (t - days(29), t),
        RangePreset::CurrentWeek => {
            let s = n.ctx.week_start_of(t);
            (s, s + days(6))
        }
        RangePreset::CurrentMonth => (month_start(t), last_day_of_month(t)),
        RangePreset::CurrentYear => (
            NaiveDate::from_ymd_opt(t.year(), 1, 1).expect("valid Jan 1"),
            NaiveDate::from_ymd_opt(t.year(), 12, 31).expect("valid Dec 31"),
        ),
        RangePreset::Custom => {
            let (Some(from), Some(to)) = (r.from, r.to) else {
                return Err(CoreError::invalid(
                    "custom range needs both a start and an end date",
                ));
            };
            if from > to {
                return Err(CoreError::invalid("range start must not be after its end"));
            }
            if (to - from).num_days() + 1 > MAX_RANGE_DAYS {
                return Err(CoreError::invalid(format!(
                    "range must be at most {MAX_RANGE_DAYS} days"
                )));
            }
            (from, to)
        }
    })
}

pub(super) fn overview(store: &Store, r: &StatsRange) -> CoreResult<OverviewStats> {
    let n = Now::of(store);
    let (from, to) = range_for(&n, r)?;
    // One grouped pass over the range (idx_occ_scheduled); totals, daily and weekly derive from it.
    let aggs = day_aggs(store, &n, from, to)?;

    let mut s = OverviewStats {
        from,
        to,
        scheduled: 0,
        completed: 0,
        completed_on_time: 0,
        completed_late: 0,
        missed: 0,
        skipped: 0,
        delayed: 0,
        delay_events: 0,
        overdue_now: 0,
        pending: 0,
        completion_rate: None,
        provisional: false,
        current_streak: 0,
        longest_streak: 0,
        daily: vec![],
        weekly: vec![],
        categories: vec![],
        activity: vec![],
        recent_events: vec![],
    };
    let mut any_pending = false;
    for a in &aggs {
        let d = &a.stat;
        s.scheduled += d.scheduled;
        s.completed += d.completed;
        s.completed_late += d.completed_late;
        s.missed += d.missed;
        s.skipped += d.skipped;
        s.delayed += d.delayed;
        s.pending += a.open_pending;
        any_pending |= d.pending > 0;
    }
    s.completed_on_time = s.completed - s.completed_late;
    s.completion_rate = rate(s.completed, s.scheduled);
    s.provisional = to >= n.today || any_pending;

    s.delay_events = store.conn.prepare_cached(
        "SELECT COUNT(*) FROM activity_events WHERE kind = 'delayed' AND at_utc >= ?1 AND at_utc < ?2",
    )?.query_row(params![fmt_utc(n.ctx.day_start(from)), fmt_utc(n.ctx.day_end(to))], |r| r.get::<_, i64>(0))? as u32;
    s.overdue_now = store.conn.prepare_cached(
        "SELECT COUNT(*) FROM occurrences WHERE outcome = 'pending' AND effective_deadline_utc <= ?1",
    )?.query_row([n.now_s()], |r| r.get::<_, i64>(0))? as u32;

    let (current, longest) = streaks(store, &n)?;
    s.current_streak = current;
    s.longest_streak = longest;

    let series_from = from.max(to - Duration::days(MAX_DAILY_POINTS - 1));
    s.daily = dense_days(series_from, to, &aggs, n.today);
    s.weekly = weekly(&n, from, to, &aggs);
    s.categories = categories(store, from, to)?;
    s.activity = activity(store, series_from, to)?;
    s.recent_events = events::recent(store, RECENT_EVENTS)?;
    Ok(s)
}

/// Group per-day aggregates into ctx weeks overlapping `[from, to]`. Only days inside the
/// range are counted, so the weekly totals add up to the range totals.
fn weekly(n: &Now, from: NaiveDate, to: NaiveDate, aggs: &[DayAgg]) -> Vec<WeekStat> {
    let mut out = Vec::new();
    let mut ws = n.ctx.week_start_of(from);
    let mut it = aggs.iter().peekable();
    while ws <= to {
        let we = ws + Duration::days(6);
        let (mut scheduled, mut completed, mut pending) = (0u32, 0u32, 0u32);
        while let Some(a) = it.peek() {
            if a.stat.date > we {
                break;
            }
            scheduled += a.stat.scheduled;
            completed += a.stat.completed;
            pending += a.stat.pending;
            it.next();
        }
        out.push(WeekStat {
            week_start: ws,
            scheduled,
            completed,
            rate: rate(completed, scheduled),
            provisional: we.min(to) >= n.today || pending > 0,
        });
        ws += Duration::days(7);
    }
    out
}

fn categories(store: &Store, from: NaiveDate, to: NaiveDate) -> CoreResult<Vec<CategoryStat>> {
    let mut st = store.conn.prepare_cached(
        "SELECT t.category_id, c.name, COUNT(*), SUM(o.outcome = 'completed')
           FROM occurrences o
           JOIN tasks t ON t.id = o.task_id
           LEFT JOIN categories c ON c.id = t.category_id
          WHERE o.scheduled_date BETWEEN ?1 AND ?2 AND o.outcome <> 'cancelled'
          GROUP BY t.category_id
          ORDER BY COUNT(*) DESC, c.name COLLATE NOCASE",
    )?;
    let rows = st.query_map(params![fmt_date(from), fmt_date(to)], |r| {
        let scheduled = r.get::<_, i64>(2)? as u32;
        let completed = r.get::<_, Option<i64>>(3)?.unwrap_or(0) as u32;
        Ok(CategoryStat {
            category_id: r.get(0)?,
            name: r
                .get::<_, Option<String>>(1)?
                .unwrap_or_else(|| "Uncategorised".into()),
            scheduled,
            completed,
            rate: rate(completed, scheduled),
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Completions by actual completion day (dense over `[from, to]`). Served by idx_occ_completed_day
/// (the unary `+` stops SQLite from picking the low-selectivity outcome index instead).
fn activity(store: &Store, from: NaiveDate, to: NaiveDate) -> CoreResult<Vec<CountByDay>> {
    let mut st = store.conn.prepare_cached(
        "SELECT completed_day, COUNT(*) FROM occurrences
          WHERE completed_day BETWEEN ?1 AND ?2 AND +outcome = 'completed'
          GROUP BY completed_day ORDER BY completed_day",
    )?;
    let rows = st.query_map(params![fmt_date(from), fmt_date(to)], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
    })?;
    let mut sparse = Vec::new();
    for row in rows {
        let (d, c) = row?;
        sparse.push((parse_date(&d)?, c as u32));
    }
    let mut out = Vec::with_capacity(((to - from).num_days() + 1).max(0) as usize);
    let mut it = sparse.into_iter().peekable();
    let mut d = from;
    while d <= to {
        let count = match it.peek() {
            Some((sd, c)) if *sd == d => {
                let c = *c;
                it.next();
                c
            }
            _ => 0,
        };
        out.push(CountByDay { date: d, count });
        d += Duration::days(1);
    }
    Ok(out)
}

/// Per deadline-day counts over all closed days, used for streaks. Rows are one per day,
/// so memory is bounded by the number of distinct days, not by history size.
pub(super) const STREAK_SQL: &str = "SELECT deadline_day, COUNT(*),
    SUM(outcome = 'completed' AND completed_late = 0),
    SUM(outcome = 'pending' AND effective_deadline_utc > ?2)
  FROM occurrences
  WHERE deadline_day < ?1 AND outcome <> 'cancelled'
  GROUP BY deadline_day
  ORDER BY deadline_day";

/// (current, longest) streak of successful closed productivity days.
///
/// A closed day (< today) with attributed occurrences is *successful* when every one of them
/// was completed on time. Days with nothing attributed are neutral (skipped over). A day whose
/// only shortfall is occurrences still pending with an effective deadline in the future
/// (delayed past the day) is undecided and also treated as neutral until resolved.
fn streaks(store: &Store, n: &Now) -> CoreResult<(u32, u32)> {
    let mut st = store.conn.prepare_cached(STREAK_SQL)?;
    let mut rows = st.query(params![fmt_date(n.today), n.now_s()])?;
    let (mut run, mut longest) = (0u32, 0u32);
    while let Some(r) = rows.next()? {
        let total: i64 = r.get(1)?;
        let good: i64 = r.get::<_, Option<i64>>(2)?.unwrap_or(0);
        let undecided: i64 = r.get::<_, Option<i64>>(3)?.unwrap_or(0);
        if good == total {
            run += 1;
            longest = longest.max(run);
        } else if good + undecided < total {
            run = 0;
        }
    }
    Ok((run, longest))
}

pub(super) fn heatmap(store: &Store, days: u32) -> CoreResult<Heatmap> {
    let n = Now::of(store);
    let len = days.clamp(HEATMAP_MIN, HEATMAP_MAX) as i64;
    let to = n.today;
    let from = to - Duration::days(len - 1);
    Ok(Heatmap {
        from,
        to,
        days: day_stats(store, &n, from, to)?,
    })
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, NaiveTime};

    use super::super::test_support::{date, Fx, TaskOpts};
    use crate::models::*;

    fn preset(p: RangePreset) -> StatsRange {
        StatsRange {
            preset: p,
            from: None,
            to: None,
        }
    }
    fn custom(from: chrono::NaiveDate, to: chrono::NaiveDate) -> StatsRange {
        StatsRange {
            preset: RangePreset::Custom,
            from: Some(from),
            to: Some(to),
        }
    }

    #[test]
    fn resolves_presets() {
        let fx = Fx::new();
        let r = |p| fx.store.resolve_range(&preset(p)).unwrap();
        let t = fx.today;
        assert_eq!(r(RangePreset::Today), (t, t));
        assert_eq!(r(RangePreset::Yesterday), (fx.d(-1), fx.d(-1)));
        assert_eq!(r(RangePreset::Last7Days), (fx.d(-6), t));
        assert_eq!(r(RangePreset::Last30Days), (fx.d(-29), t));
        assert_eq!(
            r(RangePreset::CurrentWeek),
            (date("2026-12-07"), date("2026-12-13")),
            "Monday week start"
        );
        assert_eq!(
            r(RangePreset::CurrentMonth),
            (date("2026-12-01"), date("2026-12-31"))
        );
        assert_eq!(
            r(RangePreset::CurrentYear),
            (date("2026-01-01"), date("2026-12-31"))
        );
        assert_eq!(
            fx.store
                .resolve_range(&custom(date("2026-01-05"), date("2026-01-05")))
                .unwrap(),
            (date("2026-01-05"), date("2026-01-05"))
        );
    }

    #[test]
    fn week_start_follows_settings() {
        let mut fx = Fx::new();
        let mut s = fx.store.settings().clone();
        s.general.week_start = 6; // Sunday
        fx.store.save_settings(s).unwrap();
        fx.ctx = fx.store.ctx();
        assert_eq!(
            fx.store
                .resolve_range(&preset(RangePreset::CurrentWeek))
                .unwrap(),
            (date("2026-12-06"), date("2026-12-12"))
        );
    }

    #[test]
    fn custom_range_validation() {
        let fx = Fx::new();
        let bad = [
            StatsRange {
                preset: RangePreset::Custom,
                from: None,
                to: Some(fx.today),
            },
            StatsRange {
                preset: RangePreset::Custom,
                from: Some(fx.today),
                to: None,
            },
            custom(fx.d(1), fx.today),
            custom(fx.d(-3660), fx.today), // 3661 days
        ];
        for r in bad {
            let e = fx.store.resolve_range(&r).unwrap_err();
            assert_eq!(e.code(), "invalid");
            assert!(fx.store.overview_stats(&r).is_err());
        }
        assert!(fx
            .store
            .resolve_range(&custom(fx.d(-3659), fx.today))
            .is_ok());
    }

    #[test]
    fn rate_counts_skipped_and_missed_as_uncompleted_and_ignores_cancelled() {
        let fx = Fx::new();
        let y = fx.d(-1);
        for (i, kind) in ["ok", "late", "skip", "miss", "cancel"].iter().enumerate() {
            let t = fx.task(&format!("t{i}"));
            let b = fx.occ(t, y);
            let b = match *kind {
                "ok" => b.completed(),
                "late" => b.completed_late(),
                "skip" => b.skipped(Some("ill")),
                "miss" => b.missed(),
                _ => b.cancelled(),
            };
            b.insert(&fx);
        }
        let s = fx
            .store
            .overview_stats(&preset(RangePreset::Yesterday))
            .unwrap();
        assert_eq!((s.from, s.to), (y, y));
        assert_eq!(s.scheduled, 4, "cancelled excluded");
        assert_eq!(s.completed, 2);
        assert_eq!(s.completed_on_time, 1);
        assert_eq!(s.completed_late, 1);
        assert_eq!(s.skipped, 1);
        assert_eq!(s.missed, 1);
        assert_eq!(s.pending, 0);
        assert_eq!(s.completion_rate, Some(50.0));
        assert!(!s.provisional, "closed day with nothing pending");
        assert_eq!(s.daily.len(), 1);
        assert_eq!(s.daily[0].rate, Some(50.0));
        assert!(!s.daily[0].provisional);

        // An empty range has no rate (not 0%).
        let e = fx
            .store
            .overview_stats(&custom(fx.d(-100), fx.d(-90)))
            .unwrap();
        assert_eq!(e.scheduled, 0);
        assert_eq!(e.completion_rate, None);
        assert!(!e.provisional);
        assert!(e.daily.iter().all(|d| d.rate.is_none()));
    }

    #[test]
    fn provisional_and_pending_and_overdue() {
        let fx = Fx::new();
        let a = fx.task("a");
        let b = fx.task("b");
        let c = fx.task("c");
        // Today: one pending (still actionable), one done.
        fx.occ(a, fx.today).insert(&fx);
        fx.occ(b, fx.today).completed().insert(&fx);
        // Three days ago: left pending and past its deadline (keep-overdue behaviour).
        fx.occ(c, fx.d(-3)).insert(&fx);

        let t = fx
            .store
            .overview_stats(&preset(RangePreset::Today))
            .unwrap();
        assert!(t.provisional);
        assert_eq!(t.scheduled, 2);
        assert_eq!(t.pending, 1);
        assert_eq!(t.completion_rate, Some(50.0));
        assert_eq!(t.overdue_now, 1, "overdue is global, not range-bound");
        assert!(t.daily[0].provisional);

        let past = fx
            .store
            .overview_stats(&custom(fx.d(-3), fx.d(-3)))
            .unwrap();
        assert!(
            past.provisional,
            "closed range with an unresolved occurrence stays provisional"
        );
        assert_eq!(
            past.pending, 0,
            "no longer actionable, so not counted as pending"
        );
        assert_eq!(past.scheduled, 1);
        assert_eq!(past.completion_rate, Some(0.0));
        assert!(past.daily[0].provisional);

        let closed = fx
            .store
            .overview_stats(&custom(fx.d(-10), fx.d(-4)))
            .unwrap();
        assert!(!closed.provisional);

        // Past its deadline but still actionable (e.g. carried forward): pending in its range and overdue.
        let d = fx.task("d");
        fx.occ(d, fx.d(-2))
            .actionable_until(fx.now + Duration::days(1))
            .insert(&fx);
        let s = fx
            .store
            .overview_stats(&custom(fx.d(-2), fx.d(-2)))
            .unwrap();
        assert_eq!((s.pending, s.overdue_now, s.scheduled), (1, 2, 1));
    }

    #[test]
    fn delayed_occurrences_and_delay_events() {
        let fx = Fx::new();
        let t = fx.task("t");
        let y = fx.d(-1);
        let o = fx
            .occ(t, y)
            .delays(2)
            .effective_deadline(fx.ctx.day_end(y) + Duration::hours(3))
            .completed_at(fx.ctx.day_end(y) + Duration::hours(2))
            .insert(&fx);
        fx.event(
            t,
            Some(o),
            "delayed",
            fx.ctx.day_start(y) + Duration::hours(9),
            "{}",
        );
        fx.event(
            t,
            Some(o),
            "delayed",
            fx.ctx.day_end(y) - Duration::minutes(1),
            "{}",
        );
        fx.event(t, Some(o), "delayed", fx.ctx.day_end(y), "{}"); // first instant of today: outside
        fx.event(
            t,
            Some(o),
            "completed",
            fx.ctx.day_start(y) + Duration::hours(10),
            "{}",
        );
        let s = fx
            .store
            .overview_stats(&preset(RangePreset::Yesterday))
            .unwrap();
        assert_eq!(s.delayed, 1);
        assert_eq!(s.delay_events, 2);
        assert_eq!(
            s.completed, 1,
            "delayed then completed = one completed occurrence in its original period"
        );
        assert_eq!(
            s.completed_late, 0,
            "completed before the effective (delayed) deadline"
        );
        assert_eq!(s.daily[0].delayed, 1);
        // Activity is by actual completion day (today), not the scheduled day.
        let w = fx
            .store
            .overview_stats(&preset(RangePreset::Last7Days))
            .unwrap();
        assert_eq!(w.activity.len(), 7);
        assert_eq!(w.activity.last().unwrap().date, fx.today);
        assert_eq!(w.activity.last().unwrap().count, 1);
        assert_eq!(w.activity.iter().map(|c| c.count).sum::<u32>(), 1);
        assert_eq!(w.recent_events.len(), 4);
    }

    #[test]
    fn reset_time_attribution() {
        // Reset 07:00: at 03:00 local on 13 Dec the productivity day is still the 12th.
        let mut fx = Fx::with_reset("07:00");
        let at3 = fx
            .ctx
            .resolve_local(date("2026-12-13").and_time(NaiveTime::from_hms_opt(3, 0, 0).unwrap()));
        fx.set_now(at3);
        assert_eq!(fx.today, date("2026-12-12"));
        let t = fx.task("t");
        let o = fx
            .occ(t, date("2026-12-12"))
            .completed_at(at3 - Duration::minutes(5))
            .insert(&fx);
        let local = |d: &str, h: u32, m: u32| {
            fx.ctx
                .resolve_local(date(d).and_time(NaiveTime::from_hms_opt(h, m, 0).unwrap()))
        };
        fx.event(t, Some(o), "delayed", local("2026-12-12", 6, 59), "{}"); // belongs to the 11th
        fx.event(t, Some(o), "delayed", local("2026-12-12", 7, 0), "{}"); // 12th
        fx.event(t, Some(o), "delayed", local("2026-12-13", 6, 59), "{}"); // 12th
        fx.event(t, Some(o), "delayed", local("2026-12-13", 7, 0), "{}"); // 13th

        let s = fx
            .store
            .overview_stats(&preset(RangePreset::Today))
            .unwrap();
        assert_eq!((s.from, s.to), (date("2026-12-12"), date("2026-12-12")));
        assert_eq!(s.completed, 1);
        assert_eq!(s.delay_events, 2);
        assert_eq!(s.activity.len(), 1);
        assert_eq!(
            s.activity[0].count, 1,
            "a 02:55 completion counts for the previous calendar day"
        );
        let y = fx
            .store
            .overview_stats(&preset(RangePreset::Yesterday))
            .unwrap();
        assert_eq!(y.delay_events, 1);
    }

    #[test]
    fn streaks_with_neutral_days_and_late_completion() {
        let fx = Fx::new();
        let a = fx.task("a");
        let b = fx.task("b");
        // -1 good (two tasks), -2 neutral, -3 good, -4 late completion (break),
        // -5..-8 good (4 days, longest), -9 skipped (break), -10 good.
        fx.occ(a, fx.d(-1)).completed().insert(&fx);
        fx.occ(b, fx.d(-1)).completed().insert(&fx);
        fx.occ(a, fx.d(-3)).completed().insert(&fx);
        fx.occ(b, fx.d(-3)).cancelled().insert(&fx); // cancelled is ignored
        fx.occ(a, fx.d(-4)).completed().insert(&fx);
        fx.occ(b, fx.d(-4)).completed_late().insert(&fx);
        for i in 5..=8 {
            fx.occ(a, fx.d(-i)).completed().insert(&fx);
        }
        fx.occ(a, fx.d(-9)).skipped(None).insert(&fx);
        fx.occ(a, fx.d(-10)).completed().insert(&fx);
        // Today is never part of a streak (not closed), even if failing so far.
        fx.occ(a, fx.today).missed().insert(&fx);

        let s = fx
            .store
            .overview_stats(&preset(RangePreset::Today))
            .unwrap();
        assert_eq!(s.current_streak, 2);
        assert_eq!(s.longest_streak, 4);
    }

    #[test]
    fn streak_attribution_uses_deadline_day_and_undecided_days_are_neutral() {
        let fx = Fx::new();
        let a = fx.task("a");
        let w = fx.task_with(
            "weekly",
            TaskOpts {
                section: "weekly",
                frequency: "weekly",
                ..Default::default()
            },
        );
        fx.occ(a, fx.d(-1)).completed().insert(&fx);
        // A weekly occurrence scheduled at the start of last week but due (deadline_day) -2 and missed:
        // it breaks the streak on its deadline day, not its scheduled day.
        fx.occ(w, fx.d(-8))
            .deadline_day(fx.d(-2))
            .period("weekly", fx.d(-8), fx.d(-1))
            .missed()
            .insert(&fx);
        fx.occ(a, fx.d(-3)).completed().insert(&fx);
        let s = fx
            .store
            .overview_stats(&preset(RangePreset::Today))
            .unwrap();
        assert_eq!((s.current_streak, s.longest_streak), (1, 1));

        // Yesterday's second task was delayed until tomorrow and is still pending: undecided, neutral.
        let fx = Fx::new();
        let a = fx.task("a");
        let b = fx.task("b");
        fx.occ(a, fx.d(-2)).completed().insert(&fx);
        fx.occ(a, fx.d(-1)).completed().insert(&fx);
        fx.occ(b, fx.d(-1))
            .delays(1)
            .effective_deadline(fx.ctx.day_end(fx.d(1)))
            .insert(&fx);
        let s = fx
            .store
            .overview_stats(&preset(RangePreset::Today))
            .unwrap();
        assert_eq!(s.current_streak, 1);
        assert_eq!(s.overdue_now, 0);
    }

    #[test]
    fn daily_is_capped_and_weekly_sums_to_totals() {
        let fx = Fx::new();
        let a = fx.task("a");
        for i in 0..400 {
            let b = fx.occ(a, fx.d(-i));
            if i % 3 == 0 {
                b.completed()
            } else {
                b.missed()
            }
            .insert(&fx);
        }
        let r = custom(fx.d(-399), fx.today);
        let s = fx.store.overview_stats(&r).unwrap();
        assert_eq!(s.scheduled, 400);
        assert_eq!(s.daily.len(), 366);
        assert_eq!(s.daily.last().unwrap().date, fx.today);
        assert_eq!(s.daily[0].date, fx.d(-365));
        assert_eq!(s.activity.len(), 366);
        assert_eq!(s.weekly.iter().map(|w| w.scheduled).sum::<u32>(), 400);
        assert_eq!(
            s.weekly.iter().map(|w| w.completed).sum::<u32>(),
            s.completed
        );
        assert_eq!(s.weekly[0].week_start, fx.ctx.week_start_of(fx.d(-399)));
        assert_eq!(
            s.weekly.last().unwrap().week_start,
            fx.ctx.week_start_of(fx.today)
        );
        assert!(s.weekly.last().unwrap().provisional);
        assert!(!s.weekly[0].provisional);
        assert!(s
            .weekly
            .windows(2)
            .all(|w| w[1].week_start - w[0].week_start == Duration::days(7)));

        let m = fx
            .store
            .overview_stats(&preset(RangePreset::CurrentMonth))
            .unwrap();
        assert_eq!(m.daily.len(), 31);
        assert!(
            m.daily[11].provisional && !m.daily[10].provisional,
            "today and later are provisional"
        );
        assert_eq!(m.weekly.len(), 5); // weeks starting 30 Nov, 7, 14, 21, 28 Dec
    }

    #[test]
    fn categories_breakdown() {
        let fx = Fx::new();
        let home = fx.category("Home");
        let work = fx.category("Work");
        let h = fx.task_with(
            "h",
            TaskOpts {
                category_id: Some(home),
                ..Default::default()
            },
        );
        let w = fx.task_with(
            "w",
            TaskOpts {
                category_id: Some(work),
                ..Default::default()
            },
        );
        let n = fx.task("n");
        for i in 1..=3 {
            fx.occ(w, fx.d(-i)).completed().insert(&fx);
        }
        fx.occ(h, fx.d(-1)).completed().insert(&fx);
        fx.occ(h, fx.d(-2)).missed().insert(&fx);
        fx.occ(n, fx.d(-1)).skipped(None).insert(&fx);
        fx.occ(n, fx.d(-2)).cancelled().insert(&fx);
        let s = fx
            .store
            .overview_stats(&preset(RangePreset::Last7Days))
            .unwrap();
        let c: Vec<_> = s
            .categories
            .iter()
            .map(|c| {
                (
                    c.category_id,
                    c.name.as_str(),
                    c.scheduled,
                    c.completed,
                    c.rate,
                )
            })
            .collect();
        assert_eq!(
            c,
            vec![
                (Some(work), "Work", 3, 3, Some(100.0)),
                (Some(home), "Home", 2, 1, Some(50.0)),
                (None, "Uncategorised", 1, 0, Some(0.0)),
            ]
        );
    }

    #[test]
    fn heatmap_clamps_and_ends_today() {
        let fx = Fx::new();
        let a = fx.task("a");
        fx.occ(a, fx.d(-2)).completed().insert(&fx);
        let h = fx.store.heatmap(1).unwrap();
        assert_eq!(h.days.len(), 7);
        assert_eq!((h.from, h.to), (fx.d(-6), fx.today));
        assert_eq!(h.days[4].completed, 1);
        assert_eq!(h.days[4].rate, Some(100.0));
        assert_eq!(fx.store.heatmap(365).unwrap().days.len(), 365);
        assert_eq!(fx.store.heatmap(100_000).unwrap().days.len(), 731);
    }
}
