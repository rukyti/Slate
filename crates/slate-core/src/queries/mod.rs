//! Read-only reporting queries (statistics, library, calendar, task detail).
//!
//! Every query here is a pure read: no writes, no reconciliation. Metric definitions are
//! documented in `docs/STATISTICS.md`. All SQL uses bound parameters only.
//!
//! Layout:
//!   - `common`   shared helpers: rate maths, per-day aggregation (`DayStat`), "today"
//!   - `stats`    range resolution, overview statistics, streaks, heatmap
//!   - `library`  task library search/filter/sort/pagination
//!   - `calendar` month grid and day detail
//!   - `detail`   task detail panel
//!   - `events`   activity event mapping
use chrono::NaiveDate;

use crate::db::Store;
use crate::error::CoreResult;
use crate::models::*;

mod calendar;
mod common;
mod detail;
mod events;
mod library;
#[cfg(test)]
mod perf;
mod stats;
#[cfg(test)]
pub(crate) mod test_support;

impl Store {
    /// Resolve a stats range preset to inclusive productivity dates `(from, to)`.
    pub fn resolve_range(&self, r: &StatsRange) -> CoreResult<(NaiveDate, NaiveDate)> {
        stats::resolve_range(self, r)
    }
    pub fn overview_stats(&self, r: &StatsRange) -> CoreResult<OverviewStats> {
        stats::overview(self, r)
    }
    /// Per-day stats for the last `days` days (clamped to 7..=731) ending today.
    pub fn heatmap(&self, days: u32) -> CoreResult<Heatmap> {
        stats::heatmap(self, days)
    }
    pub fn query_library(&self, q: &LibraryQuery) -> CoreResult<Page<Occurrence>> {
        library::query(self, q)
    }
    pub fn task_detail(&self, id: Id) -> CoreResult<TaskDetail> {
        detail::task_detail(self, id)
    }
    pub fn calendar_month(&self, year: i32, month: u32) -> CoreResult<CalendarMonth> {
        calendar::month(self, year, month)
    }
    pub fn day_detail(&self, date: NaiveDate) -> CoreResult<DayDetail> {
        calendar::day_detail(self, date)
    }
    /// Latest activity events, newest first (limit clamped to 1..=500).
    pub fn recent_events(&self, limit: u32) -> CoreResult<Vec<ActivityEvent>> {
        events::recent(self, limit)
    }
}
