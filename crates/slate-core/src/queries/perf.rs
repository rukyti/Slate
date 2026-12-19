//! Query-plan checks (always run) and a large-history timing test (`#[ignore]`d).
//!
//! Timing run: `cargo test -p slate-core --release -- --ignored perf --nocapture`
use std::sync::Arc;
use std::time::{Duration as StdDuration, Instant};

use chrono::{Duration, NaiveDate};
use rusqlite::{params, Connection};

use super::common::DAY_AGG_SQL;
use super::stats::STREAK_SQL;
use super::test_support::Fx;
use crate::db::Store;
use crate::engine::widget::WIDGET_IDS_SQL;
use crate::models::*;
use crate::time::{fmt_date, fmt_utc, FixedClock};

fn plan(conn: &Connection, sql: &str, n_params: usize) -> String {
    let mut st = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
    let args: Vec<String> = (0..n_params).map(|_| "2026-01-01".to_string()).collect();
    let rows = st
        .query_map(rusqlite::params_from_iter(args.iter()), |r| {
            r.get::<_, String>(3)
        })
        .unwrap();
    rows.map(|r| r.unwrap()).collect::<Vec<_>>().join(" | ")
}

/// The hot reporting queries must seek an index instead of scanning `occurrences`.
#[test]
fn query_plans_use_indexes() {
    let fx = Fx::new();
    let c = fx.conn();
    let checks: &[(&str, usize, &str)] = &[
        (DAY_AGG_SQL, 3, "idx_occ_scheduled"),
        (STREAK_SQL, 2, "idx_occ_deadline_day"),
        ("SELECT COUNT(*) FROM occurrences WHERE outcome = 'pending' AND effective_deadline_utc <= ?1", 1, "idx_occ_outcome_actionable"),
        ("SELECT COUNT(*) FROM activity_events WHERE kind = 'delayed' AND at_utc >= ?1 AND at_utc < ?2", 2, "idx_events_at"),
        ("SELECT completed_day, COUNT(*) FROM occurrences WHERE completed_day BETWEEN ?1 AND ?2 AND +outcome = 'completed' GROUP BY completed_day", 2, "idx_occ_completed_day"),
        ("SELECT id FROM occurrences WHERE task_id = ?1 AND outcome <> 'cancelled' ORDER BY scheduled_date DESC LIMIT 25", 1, "idx_occ_task"),
    ];
    for (sql, n, index) in checks {
        let p = plan(c, sql, *n);
        assert!(p.contains(index), "expected {index} in plan for {sql}: {p}");
    }
    let p = plan(c, WIDGET_IDS_SQL, 3);
    for index in [
        "idx_occ_scheduled",
        "idx_occ_outcome_actionable",
        "idx_occ_resolved",
    ] {
        assert!(p.contains(index), "expected {index} in widget plan: {p}");
    }
    assert!(!p.contains("SCAN occurrences"), "widget plan scans: {p}");
}

/// Deterministic pseudo-random numbers (no extra dependency).
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Seed `tasks` daily tasks over `days` days ending today: tasks * days occurrences plus
/// completion/delay events. Returns (occurrences, events).
fn seed(store: &Store, tasks: i64, days: i64) -> (u64, u64) {
    let ctx = store.ctx();
    let now = store.now();
    let today = ctx.date_of(now);
    let c = &store.conn;
    c.execute_batch("BEGIN").unwrap();
    let cats: Vec<i64> = ["Home", "Work", "Health", "Admin"]
        .iter()
        .map(|n| {
            c.execute(
                "INSERT INTO categories(name, created_utc) VALUES(?1, ?2)",
                params![n, fmt_utc(now)],
            )
            .unwrap();
            c.last_insert_rowid()
        })
        .collect();
    let mut rng = Lcg(42);
    let mut task_ids = Vec::new();
    for i in 0..tasks {
        let cat = if i % 5 == 4 {
            None
        } else {
            Some(cats[(i % 4) as usize])
        };
        c.execute(
            "INSERT INTO tasks(uuid, title, notes, section, priority, category_id, display_order, created_utc, updated_utc)
             VALUES(?1, ?2, ?3, 'daily', ?4, ?5, ?6, ?7, ?7)",
            params![format!("t-{i}"), format!("Task number {i} water plants"), format!("notes for {i}"), i % 4, cat, i, fmt_utc(now - Duration::days(days + 1))],
        ).unwrap();
        let tid = c.last_insert_rowid();
        c.execute("INSERT INTO schedule_revisions(task_id, effective_from, frequency, start_date, title_snapshot, created_utc)
                   VALUES(?1, '2000-01-01', 'daily', '2000-01-01', 'x', ?2)", params![tid, fmt_utc(now)]).unwrap();
        task_ids.push((tid, c.last_insert_rowid()));
    }
    let mut occ = c.prepare(
        "INSERT INTO occurrences(uuid, task_id, revision_id, title_snapshot, section, frequency, period_start, period_end,
           scheduled_date, timezone, original_deadline_utc, effective_deadline_utc, actionable_until_utc, deadline_day,
           outcome, completed_utc, completed_day, completed_late, skipped_utc, delay_count, created_utc)
         VALUES(?1, ?2, ?3, ?4, 'daily', 'daily', ?5, ?6, ?5, 'UTC', ?7, ?8, ?8, ?5, ?9, ?10, ?11, ?12, ?13, ?14, ?15)").unwrap();
    let mut ev = c.prepare("INSERT INTO activity_events(task_id, occurrence_id, kind, at_utc, payload) VALUES(?1, ?2, ?3, ?4, '{}')").unwrap();
    let (mut n_occ, mut n_ev) = (0u64, 0u64);
    for back in (0..days).rev() {
        let d: NaiveDate = today - Duration::days(back);
        let (start, end) = (ctx.day_start(d), ctx.day_end(d));
        for (k, (tid, rev)) in task_ids.iter().enumerate() {
            let roll = rng.below(100);
            let delays = if rng.below(100) < 5 {
                1 + rng.below(2) as i64
            } else {
                0
            };
            let eff = end + Duration::hours(3 * delays);
            let (outcome, completed, late, skipped) = if back == 0 {
                if roll < 50 {
                    ("completed", Some(start + Duration::hours(9)), false, None)
                } else {
                    ("pending", None, false, None)
                }
            } else if roll < 70 {
                (
                    "completed",
                    Some(start + Duration::hours(8 + rng.below(12) as i64)),
                    false,
                    None,
                )
            } else if roll < 78 {
                ("completed", Some(eff + Duration::hours(1)), true, None)
            } else if roll < 86 {
                ("skipped", None, false, Some(start + Duration::hours(10)))
            } else if roll < 98 {
                ("missed", None, false, None)
            } else {
                ("cancelled", None, false, None)
            };
            occ.execute(params![
                format!("o-{k}-{back}"),
                tid,
                rev,
                format!("Task number {k} water plants"),
                fmt_date(d),
                fmt_date(d + Duration::days(1)),
                fmt_utc(end),
                fmt_utc(eff),
                outcome,
                completed.map(fmt_utc),
                completed.map(|t| fmt_date(ctx.date_of(t))),
                late,
                skipped.map(fmt_utc),
                delays,
                fmt_utc(start),
            ])
            .unwrap();
            let oid = c.last_insert_rowid();
            n_occ += 1;
            if let Some(t) = completed {
                ev.execute(params![tid, oid, "completed", fmt_utc(t)])
                    .unwrap();
                n_ev += 1;
            }
            for j in 0..delays {
                ev.execute(params![
                    tid,
                    oid,
                    "delayed",
                    fmt_utc(start + Duration::hours(6 + j))
                ])
                .unwrap();
                n_ev += 1;
            }
        }
    }
    drop(occ);
    drop(ev);
    c.execute_batch("COMMIT").unwrap();
    (n_occ, n_ev)
}

fn time<T>(label: &str, runs: u32, mut f: impl FnMut() -> T) -> StdDuration {
    let t0 = Instant::now();
    let _ = f();
    let cold = t0.elapsed();
    let mut samples: Vec<StdDuration> = (0..runs)
        .map(|_| {
            let t = Instant::now();
            let _ = f();
            t.elapsed()
        })
        .collect();
    samples.sort();
    let median = samples[samples.len() / 2];
    println!(
        "  {label:<44} first {:>8.2} ms   median of {runs} {:>8.2} ms",
        cold.as_secs_f64() * 1e3,
        median.as_secs_f64() * 1e3
    );
    median
}

#[test]
#[ignore = "perf: seeds ~51k occurrences; run with --release -- --ignored perf --nocapture"]
fn perf_large_history() {
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(FixedClock::new(chrono::Utc::now()));
    let store = Store::open_with_clock(&dir.path().join("slate.sqlite3"), clock).unwrap();
    let t0 = Instant::now();
    let (n_occ, n_ev) = seed(&store, 70, 730);
    println!("perf: zone {}, seeded {n_occ} occurrences + {n_ev} events over 730 days in {:.2} s (file-backed, WAL)",
             store.ctx().tz.name(), t0.elapsed().as_secs_f64());
    let today = store.ctx().date_of(store.now());
    let runs = 20;
    time("overview_stats(Last30Days)", runs, || {
        store
            .overview_stats(&StatsRange {
                preset: RangePreset::Last30Days,
                from: None,
                to: None,
            })
            .unwrap()
    });
    time("overview_stats(CurrentYear)", runs, || {
        store
            .overview_stats(&StatsRange {
                preset: RangePreset::CurrentYear,
                from: None,
                to: None,
            })
            .unwrap()
    });
    time("heatmap(365)", runs, || store.heatmap(365).unwrap());
    time("query_library page 0, text \"plants\"", runs, || {
        let p = store
            .query_library(&LibraryQuery {
                text: Some("plants".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(p.items.len(), 50);
        p
    });
    time("query_library page 0, no filter, sched desc", runs, || {
        store
            .query_library(&LibraryQuery {
                descending: true,
                ..Default::default()
            })
            .unwrap()
    });
    time("query_library status=missed, page 10", runs, || {
        store
            .query_library(&LibraryQuery {
                status: Some(StatusFilter::Missed),
                page: 10,
                ..Default::default()
            })
            .unwrap()
    });
    time("calendar_month(current)", runs, || {
        use chrono::Datelike;
        store.calendar_month(today.year(), today.month()).unwrap()
    });
    time("day_detail(yesterday)", runs, || {
        store.day_detail(today - Duration::days(1)).unwrap()
    });
    time("recent_events(20)", runs, || {
        store.recent_events(20).unwrap()
    });
    println!("  -- components --");
    let c = &store.conn;
    let now_s = fmt_utc(store.now());
    let (y0, y1) = (fmt_date(today - Duration::days(364)), fmt_date(today));
    let raw = |sql: &str, p: &[&dyn rusqlite::ToSql]| {
        let mut st = c.prepare_cached(sql).unwrap();
        let n = st.query(p).unwrap().mapped(|_| Ok(())).count();
        n
    };
    time("streak scan (all history)", runs, || {
        raw(STREAK_SQL, &[&y1, &now_s])
    });
    time("day aggregation, 365 days", runs, || {
        raw(DAY_AGG_SQL, &[&y0, &y1, &now_s])
    });
    time("category breakdown, 365 days", runs, || {
        raw("SELECT t.category_id, c.name, COUNT(*), SUM(o.outcome = 'completed') FROM occurrences o JOIN tasks t ON t.id = o.task_id LEFT JOIN categories c ON c.id = t.category_id WHERE o.scheduled_date BETWEEN ?1 AND ?2 AND o.outcome <> 'cancelled' GROUP BY t.category_id", &[&y0, &y1])
    });

    println!("  -- with proposed covering indexes --");
    c.execute_batch("CREATE INDEX idx_occ_deadline_stats ON occurrences(deadline_day, outcome, completed_late, effective_deadline_utc);
                     CREATE INDEX idx_occ_sched_stats ON occurrences(scheduled_date, outcome, completed_late, delay_count, actionable_until_utc);").unwrap();
    time("streak scan (all history)", runs, || {
        raw(STREAK_SQL, &[&y1, &now_s])
    });
    time("day aggregation, 365 days", runs, || {
        raw(DAY_AGG_SQL, &[&y0, &y1, &now_s])
    });
    time("overview_stats(Last30Days)", runs, || {
        store
            .overview_stats(&StatsRange {
                preset: RangePreset::Last30Days,
                from: None,
                to: None,
            })
            .unwrap()
    });
    time("overview_stats(CurrentYear)", runs, || {
        store
            .overview_stats(&StatsRange {
                preset: RangePreset::CurrentYear,
                from: None,
                to: None,
            })
            .unwrap()
    });
    time("heatmap(365)", runs, || store.heatmap(365).unwrap());
    println!(
        "  plans: {}\n         {}",
        plan(c, STREAK_SQL, 2),
        plan(c, DAY_AGG_SQL, 3)
    );
    let s = store
        .overview_stats(&StatsRange {
            preset: RangePreset::Last30Days,
            from: None,
            to: None,
        })
        .unwrap();
    println!(
        "  sanity: last30 scheduled={} rate={:?} streak={}/{}",
        s.scheduled,
        s.completion_rate.map(|r| r.round()),
        s.current_streak,
        s.longest_streak
    );
}
