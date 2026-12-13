//! Task library: search, filter, sort and paginate occurrences.
//!
//! The WHERE clause is assembled from fixed SQL fragments; every user-supplied value is a
//! bound parameter (never interpolated). Cancelled occurrences are never listed.
use rusqlite::{params_from_iter, types::Value};

use super::common::Now;
use crate::db::Store;
use crate::engine::rows::{map_occurrence, OCC_SELECT};
use crate::error::CoreResult;
use crate::models::*;
use crate::time::fmt_date;

pub(super) const DEFAULT_PAGE_SIZE: u32 = 50;
pub(super) const MAX_PAGE_SIZE: u32 = 200;
/// Longest accepted search text (characters); longer input is truncated.
const MAX_TEXT: usize = 200;

/// Escape `\`, `%` and `_` for a LIKE pattern used with `ESCAPE '\'`.
pub(super) fn like_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for ch in s.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// WHERE clause (starting with "WHERE") plus its positional parameters.
pub(super) struct Filter {
    pub sql: String,
    pub args: Vec<Value>,
    /// True when a condition references `t` (tasks) or `c` (categories).
    pub needs_joins: bool,
}

impl Filter {
    fn new() -> Self {
        Self {
            sql: String::from("WHERE o.outcome <> 'cancelled'"),
            args: Vec::new(),
            needs_joins: false,
        }
    }
    /// Append `AND <frag>`, where every `?` in `frag` is replaced by the next positional
    /// parameter number and bound to the corresponding value in `vals`.
    fn and(&mut self, frag: &str, vals: Vec<Value>) {
        self.needs_joins |= frag.contains("t.") || frag.contains("c.");
        self.sql.push_str(" AND ");
        let mut vals = vals.into_iter();
        for ch in frag.chars() {
            if ch == '?' {
                self.args
                    .push(vals.next().expect("one value per placeholder"));
                self.sql.push_str(&format!("?{}", self.args.len()));
            } else {
                self.sql.push(ch);
            }
        }
        debug_assert!(vals.next().is_none(), "more values than placeholders");
    }
}

pub(super) fn build_filter(q: &LibraryQuery, n: &Now) -> Filter {
    let mut f = Filter::new();
    let now = Value::Text(n.now_s());
    let date = |d: chrono::NaiveDate| Value::Text(fmt_date(d));

    if let Some(text) = q.text.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        let text: String = text.chars().take(MAX_TEXT).collect();
        let pat = Value::Text(format!("%{}%", like_escape(&text)));
        // LIKE is case-insensitive for ASCII letters in SQLite.
        f.and(
            "(o.title_snapshot LIKE ? ESCAPE '\\' OR t.title LIKE ? ESCAPE '\\' OR t.notes LIKE ? ESCAPE '\\' OR c.name LIKE ? ESCAPE '\\')",
            vec![pat.clone(), pat.clone(), pat.clone(), pat],
        );
    }
    if let Some(id) = q.category_id {
        f.and("t.category_id = ?", vec![Value::Integer(id)]);
    }
    if let Some(fr) = q.frequency {
        f.and("o.frequency = ?", vec![Value::Text(fr.as_str().into())]);
    }
    if let Some(p) = q.priority {
        f.and("t.priority = ?", vec![Value::Integer(p.to_i64())]);
    }
    if let Some(id) = q.task_id {
        f.and("o.task_id = ?", vec![Value::Integer(id)]);
    }
    if let Some(d) = q.scheduled_from {
        f.and("o.scheduled_date >= ?", vec![date(d)]);
    }
    if let Some(d) = q.scheduled_to {
        f.and("o.scheduled_date <= ?", vec![date(d)]);
    }
    if let Some(d) = q.completed_from {
        f.and("o.completed_day >= ?", vec![date(d)]);
    }
    if let Some(d) = q.completed_to {
        f.and("o.completed_day <= ?", vec![date(d)]);
    }
    if let Some(s) = q.status {
        match s {
            StatusFilter::Pending => f.and(
                "o.outcome = 'pending' AND o.effective_deadline_utc > ?",
                vec![now],
            ),
            StatusFilter::Overdue => f.and(
                "o.outcome = 'pending' AND o.effective_deadline_utc <= ?",
                vec![now],
            ),
            StatusFilter::Delayed => f.and("o.delay_count > 0", vec![]),
            StatusFilter::Completed => f.and("o.outcome = 'completed'", vec![]),
            StatusFilter::Missed => f.and("o.outcome = 'missed'", vec![]),
            StatusFilter::Skipped => f.and("o.outcome = 'skipped'", vec![]),
        }
    }
    f
}

/// ORDER BY clause. Every variant ends with `o.id` so pagination is stable.
pub(super) fn order_by(sort: LibrarySort, descending: bool) -> String {
    let dir = if descending { "DESC" } else { "ASC" };
    match sort {
        LibrarySort::Created => format!("ORDER BY o.created_utc {dir}, o.id {dir}"),
        // Never-completed rows go last in both directions.
        LibrarySort::Completed => format!("ORDER BY o.completed_utc IS NULL, o.completed_utc {dir}, o.id {dir}"),
        LibrarySort::Deadline => format!("ORDER BY o.effective_deadline_utc {dir}, o.id {dir}"),
        // Descending = most urgent first.
        LibrarySort::Priority => format!("ORDER BY t.priority {dir}, o.scheduled_date DESC, o.id {dir}"),
        LibrarySort::Alphabetical => format!("ORDER BY o.title_snapshot COLLATE NOCASE {dir}, o.id {dir}"),
        LibrarySort::Delays => format!("ORDER BY o.delay_count {dir}, o.id {dir}"),
        LibrarySort::Manual => format!(
            "ORDER BY CASE o.section WHEN 'daily' THEN 0 WHEN 'weekly' THEN 1 ELSE 2 END {dir}, t.display_order {dir}, o.scheduled_date DESC, o.id {dir}"
        ),
        LibrarySort::Scheduled => format!("ORDER BY o.scheduled_date {dir}, o.id {dir}"),
    }
}

pub(super) fn page_size(requested: u32) -> u32 {
    if requested == 0 {
        DEFAULT_PAGE_SIZE
    } else {
        requested.clamp(1, MAX_PAGE_SIZE)
    }
}

pub(super) fn query(store: &Store, q: &LibraryQuery) -> CoreResult<Page<Occurrence>> {
    let n = Now::of(store);
    let f = build_filter(q, &n);
    let size = page_size(q.page_size);

    // Every occurrence has exactly one task (FK, NOT NULL) and at most one category, so the
    // joins only matter for the count when a condition references them.
    let joins = if f.needs_joins {
        "JOIN tasks t ON t.id = o.task_id LEFT JOIN categories c ON c.id = t.category_id"
    } else {
        ""
    };
    let count_sql = format!("SELECT COUNT(*) FROM occurrences o {joins} {}", f.sql);
    let total: i64 = store
        .conn
        .prepare_cached(&count_sql)?
        .query_row(params_from_iter(f.args.iter()), |r| r.get(0))?;

    let mut args = f.args.clone();
    let limit_at = args.len() + 1;
    args.push(Value::Integer(size as i64));
    args.push(Value::Integer(q.page as i64 * size as i64));
    let sql = format!(
        "{OCC_SELECT} {} {} LIMIT ?{} OFFSET ?{}",
        f.sql,
        order_by(q.sort.unwrap_or(LibrarySort::Scheduled), q.descending),
        limit_at,
        limit_at + 1
    );
    let mut st = store.conn.prepare_cached(&sql)?;
    let rows = st.query_map(params_from_iter(args), |r| {
        map_occurrence(r, n.now, n.today)
    })?;
    Ok(Page {
        items: rows.collect::<Result<_, _>>()?,
        total: total as u64,
        page: q.page,
        page_size: size,
    })
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::super::test_support::{Fx, TaskOpts};
    use super::*;

    fn titles(p: &Page<Occurrence>) -> Vec<String> {
        p.items.iter().map(|o| o.title.clone()).collect()
    }

    #[test]
    fn escape() {
        assert_eq!(like_escape("50%_a\\b"), "50\\%\\_a\\\\b");
    }

    #[test]
    fn page_size_clamp() {
        assert_eq!(page_size(0), 50);
        assert_eq!(page_size(1), 1);
        assert_eq!(page_size(10_000), 200);
    }

    #[test]
    fn text_search_is_case_insensitive_and_escapes_wildcards() {
        let fx = Fx::new();
        let money = fx.category("Money");
        let a = fx.task("Save 50% of salary");
        let b = fx.task("Save 50 dollars");
        let c = fx.task_with(
            "Pay rent",
            TaskOpts {
                notes: "landlord_ref 12".into(),
                ..Default::default()
            },
        );
        let d = fx.task_with(
            "Budget",
            TaskOpts {
                category_id: Some(money),
                ..Default::default()
            },
        );
        for t in [a, b, c, d] {
            fx.occ(t, fx.d(-1)).insert(&fx);
        }

        let q = |text: &str| {
            fx.store
                .query_library(&LibraryQuery {
                    text: Some(text.into()),
                    ..Default::default()
                })
                .unwrap()
        };
        assert_eq!(
            titles(&q("50%")),
            vec!["Save 50% of salary"],
            "% is literal"
        );
        assert_eq!(q("50").total, 2);
        assert_eq!(q("SAVE").total, 2, "case-insensitive");
        assert_eq!(
            titles(&q("l_r")),
            Vec::<String>::new(),
            "_ is literal (would match 'lar' in 'dollars')"
        );
        assert_eq!(titles(&q("rd_r")), vec!["Pay rent"], "notes are searched");
        assert_eq!(
            titles(&q("money")),
            vec!["Budget"],
            "category name is searched"
        );
        assert_eq!(q("  ").total, 4, "blank text = no filter");
        assert_eq!(q("'; DROP TABLE occurrences; --").total, 0);
        assert_eq!(q("save").total, 2);
    }

    #[test]
    fn title_snapshot_is_shown_and_searched() {
        let fx = Fx::new();
        let a = fx.task("New name");
        fx.occ(a, fx.d(-2)).title("Old name").insert(&fx);
        fx.occ(a, fx.d(-1)).insert(&fx);
        let p = fx
            .store
            .query_library(&LibraryQuery {
                text: Some("old".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(titles(&p), vec!["Old name"]);
    }

    #[test]
    fn status_filters() {
        let fx = Fx::new();
        let t = fx.task("t");
        fx.occ(t, fx.today).title("pending").insert(&fx);
        fx.occ(t, fx.d(-1)).title("overdue").insert(&fx);
        fx.occ(t, fx.d(-2))
            .title("done")
            .delays(1)
            .completed()
            .insert(&fx);
        fx.occ(t, fx.d(-3)).title("missed").missed().insert(&fx);
        fx.occ(t, fx.d(-4))
            .title("skipped")
            .skipped(Some("rain"))
            .insert(&fx);
        fx.occ(t, fx.d(-5))
            .title("cancelled")
            .cancelled()
            .insert(&fx);
        fx.occ(t, fx.d(-6))
            .title("delayed-pending")
            .delays(2)
            .effective_deadline(fx.now + Duration::hours(1))
            .insert(&fx);

        let q = |s: Option<StatusFilter>| {
            let mut v = titles(
                &fx.store
                    .query_library(&LibraryQuery {
                        status: s,
                        sort: Some(LibrarySort::Scheduled),
                        descending: true,
                        ..Default::default()
                    })
                    .unwrap(),
            );
            v.sort();
            v
        };
        assert_eq!(q(None).len(), 6, "cancelled never listed");
        assert_eq!(
            q(Some(StatusFilter::Pending)),
            vec!["delayed-pending", "pending"]
        );
        assert_eq!(q(Some(StatusFilter::Overdue)), vec!["overdue"]);
        assert_eq!(
            q(Some(StatusFilter::Delayed)),
            vec!["delayed-pending", "done"]
        );
        assert_eq!(q(Some(StatusFilter::Completed)), vec!["done"]);
        assert_eq!(q(Some(StatusFilter::Missed)), vec!["missed"]);
        assert_eq!(q(Some(StatusFilter::Skipped)), vec!["skipped"]);

        let p = fx
            .store
            .query_library(&LibraryQuery {
                status: Some(StatusFilter::Overdue),
                ..Default::default()
            })
            .unwrap();
        assert!(p.items[0].is_overdue);
        assert_eq!(p.items[0].state, OccurrenceState::Overdue);
        let p = fx
            .store
            .query_library(&LibraryQuery {
                status: Some(StatusFilter::Skipped),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(p.items[0].skip_reason.as_deref(), Some("rain"));
    }

    #[test]
    fn field_filters() {
        let fx = Fx::new();
        let cat = fx.category("C");
        let a = fx.task_with(
            "a",
            TaskOpts {
                priority: 3,
                category_id: Some(cat),
                ..Default::default()
            },
        );
        let b = fx.task_with(
            "b",
            TaskOpts {
                section: "weekly",
                frequency: "weekly",
                ..Default::default()
            },
        );
        for i in 1..=5 {
            fx.occ(a, fx.d(-i)).completed().insert(&fx);
        }
        let mut w = fx.occ(b, fx.d(-6)).period("weekly", fx.d(-6), fx.d(1));
        w.frequency = "weekly";
        w.effective_deadline(fx.ctx.day_end(fx.today))
            .completed_late()
            .insert(&fx);

        let q = |q: LibraryQuery| fx.store.query_library(&q).unwrap().total;
        assert_eq!(q(LibraryQuery::default()), 6);
        assert_eq!(
            q(LibraryQuery {
                category_id: Some(cat),
                ..Default::default()
            }),
            5
        );
        assert_eq!(
            q(LibraryQuery {
                frequency: Some(Frequency::Weekly),
                ..Default::default()
            }),
            1
        );
        assert_eq!(
            q(LibraryQuery {
                priority: Some(Priority::Urgent),
                ..Default::default()
            }),
            5
        );
        assert_eq!(
            q(LibraryQuery {
                priority: Some(Priority::Low),
                ..Default::default()
            }),
            0
        );
        assert_eq!(
            q(LibraryQuery {
                task_id: Some(b),
                ..Default::default()
            }),
            1
        );
        assert_eq!(
            q(LibraryQuery {
                scheduled_from: Some(fx.d(-3)),
                scheduled_to: Some(fx.d(-2)),
                ..Default::default()
            }),
            2
        );
        // The late weekly completion happened on its deadline day + 1h => completed_day = today + 1.
        assert_eq!(
            q(LibraryQuery {
                completed_from: Some(fx.d(1)),
                ..Default::default()
            }),
            1
        );
        assert_eq!(
            q(LibraryQuery {
                completed_from: Some(fx.d(-2)),
                completed_to: Some(fx.d(-1)),
                ..Default::default()
            }),
            2
        );
        assert_eq!(
            q(LibraryQuery {
                category_id: Some(cat),
                task_id: Some(b),
                ..Default::default()
            }),
            0
        );
    }

    #[test]
    fn sorts_and_pagination() {
        let fx = Fx::new();
        let low = fx.task_with(
            "banana",
            TaskOpts {
                priority: 0,
                display_order: 2,
                ..Default::default()
            },
        );
        let urgent = fx.task_with(
            "Apple",
            TaskOpts {
                priority: 3,
                display_order: 1,
                ..Default::default()
            },
        );
        let wk = fx.task_with(
            "cherry",
            TaskOpts {
                priority: 2,
                section: "weekly",
                display_order: 0,
                ..Default::default()
            },
        );
        fx.occ(low, fx.d(-3))
            .delays(3)
            .created(fx.now - Duration::days(1))
            .completed()
            .insert(&fx);
        fx.occ(urgent, fx.d(-2))
            .created(fx.now - Duration::days(3))
            .insert(&fx);
        fx.occ(wk, fx.d(-1))
            .period("weekly", fx.d(-1), fx.d(6))
            .delays(1)
            .created(fx.now - Duration::days(2))
            .completed()
            .insert(&fx);

        let q = |sort, desc| {
            titles(
                &fx.store
                    .query_library(&LibraryQuery {
                        sort: Some(sort),
                        descending: desc,
                        ..Default::default()
                    })
                    .unwrap(),
            )
        };
        assert_eq!(
            q(LibrarySort::Scheduled, true),
            vec!["cherry", "Apple", "banana"]
        );
        assert_eq!(
            q(LibrarySort::Scheduled, false),
            vec!["banana", "Apple", "cherry"]
        );
        assert_eq!(
            titles(&fx.store.query_library(&LibraryQuery::default()).unwrap()),
            vec!["banana", "Apple", "cherry"],
            "default = scheduled"
        );
        assert_eq!(
            q(LibrarySort::Created, true),
            vec!["banana", "cherry", "Apple"]
        );
        assert_eq!(
            q(LibrarySort::Priority, true),
            vec!["Apple", "cherry", "banana"]
        );
        assert_eq!(
            q(LibrarySort::Alphabetical, false),
            vec!["Apple", "banana", "cherry"]
        );
        assert_eq!(
            q(LibrarySort::Delays, true),
            vec!["banana", "cherry", "Apple"]
        );
        assert_eq!(
            q(LibrarySort::Deadline, false),
            vec!["banana", "Apple", "cherry"]
        );
        assert_eq!(
            q(LibrarySort::Completed, true),
            vec!["cherry", "banana", "Apple"],
            "never-completed last"
        );
        assert_eq!(
            q(LibrarySort::Completed, false),
            vec!["banana", "cherry", "Apple"],
            "never-completed last"
        );
        assert_eq!(
            q(LibrarySort::Manual, false),
            vec!["Apple", "banana", "cherry"],
            "daily section by display order, then weekly"
        );

        // Pagination with a stable tie-break on id (all rows share the same scheduled date).
        let fx = Fx::new();
        let ids: Vec<_> = (0..7)
            .map(|i| {
                let t = fx.task(&format!("t{i}"));
                fx.occ(t, fx.d(-1)).insert(&fx)
            })
            .collect();
        let page = |p| {
            fx.store
                .query_library(&LibraryQuery {
                    page: p,
                    page_size: 3,
                    ..Default::default()
                })
                .unwrap()
        };
        let (p0, p1, p2, p3) = (page(0), page(1), page(2), page(3));
        assert_eq!((p0.total, p0.page_size, p0.page), (7, 3, 0));
        let got: Vec<_> = [&p0, &p1, &p2]
            .iter()
            .flat_map(|p| p.items.iter().map(|o| o.id))
            .collect();
        assert_eq!(got, ids);
        assert_eq!(p2.items.len(), 1);
        assert!(p3.items.is_empty());
        assert_eq!(p3.total, 7);
    }
}
