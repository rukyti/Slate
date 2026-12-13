# Statistics, library and calendar: definitions

All reporting queries live in `crates/slate-core/src/queries/` and only read the database.
Every number below comes from stored occurrences (one row per scheduled instance of a task)
and the append-only activity log. Nothing is estimated or extrapolated.

## Days, ranges and "today"

- **Productivity day.** A day starts at the configured daily reset time (Settings > General),
  in the current local time zone. With reset 07:00, something done at 03:00 on the 13th counts
  for the 12th. `today` is the productivity day that contains "now".
- **Weeks** start on the configured week-start day. **Months** and **years** are calendar
  months/years of productivity days.
- **Range presets** (all inclusive):

  | Preset | From | To |
  |---|---|---|
  | Today | today | today |
  | Yesterday | today - 1 | today - 1 |
  | Last 7 days | today - 6 | today |
  | Last 30 days | today - 29 | today |
  | Current week | week start | week start + 6 |
  | Current month | 1st | last day of month |
  | Current year | 1 Jan | 31 Dec |
  | Custom | `from` | `to` (both required, `from <= to`, at most 3660 days) |

## Scheduled performance

An occurrence belongs to the range when its **original scheduled date** is inside the range,
even if it was delayed or completed later. A task that was delayed twice and then completed is
**one completed occurrence** in its original period.

- **Cancelled** occurrences (removed by a schedule edit) are ignored everywhere.
- **Future** occurrences that have not been generated yet do not exist, so they are never counted.

| Metric | Definition | Tooltip |
|---|---|---|
| Scheduled | Occurrences scheduled in the range (all outcomes except cancelled). | "Tasks that were due in this period." |
| Completed | Outcome = completed. | "Tasks you completed, whenever you completed them." |
| Completed on time | Completed and not after the effective (possibly delayed) deadline. | "Completed by the deadline, including any delay you set." |
| Completed late | Completed after the effective deadline. | "Completed after the deadline." |
| Skipped | Outcome = skipped. Counts as not completed. | "Tasks you chose to skip. They count as not completed." |
| Missed | Outcome = missed (period ended unresolved). Counts as not completed. | "The period ended before these were completed or skipped." |
| Delayed | Occurrences in the range with at least one delay. | "Tasks you postponed at least once." |
| Delay events | `delayed` activity events whose time falls inside the range (from the start of the first day to the end of the last day). | "How many times you postponed something in this period." |
| Overdue now | Pending occurrences whose effective deadline has passed, **across all dates** (not limited to the range). | "Unfinished tasks that are past their deadline right now." |
| Pending | Pending occurrences in the range that can still be acted on (`actionable_until` is in the future). | "Still open and can still be completed." |
| Completion % | `completed / scheduled * 100`. Shown as "-" (no value) when nothing was scheduled. | "Completed tasks divided by all tasks due in this period. Skipped and missed count as not completed." |
| Provisional | The range reaches today or later, or still contains a pending occurrence. | "This period isn't finished yet, so the numbers can still change." |

### Series

- **Daily** (`daily`): one entry per day of the range, grouped by scheduled date; for long
  ranges only the most recent 366 days. A day is provisional when it is today or later, or
  still has pending occurrences. Days with nothing scheduled have no rate.
- **Weekly trend** (`weekly`): one entry per week (configured week start) overlapping the range.
  Only days inside the range are counted, so weekly totals add up to the range totals; the first
  and last weeks can therefore be partial.
- **Categories**: per category (the task's *current* category; tasks without one are grouped as
  "Uncategorised"), scheduled vs completed, sorted by scheduled count.
- **Activity** (`activity`): completions by the **day they were actually completed**
  (productivity day of the completion time), same window as the daily series. This is the
  "what did I do on each day" view and is deliberately separate from scheduled performance.
- **Recent events**: the 20 newest activity-log entries (global).
- **Heatmap**: per-day stats for the last N days ending today (N clamped to 7-731).
- **Calendar month**: per-day stats for every day of the month (by scheduled date).
  **Day detail** lists the occurrences scheduled that day (except cancelled) and, separately,
  everything completed that day (whatever day it was scheduled for).

## Streaks

Each occurrence (except cancelled) is attributed to its **deadline day**: the productivity day
that contains its original deadline (for a weekly task that is the day it is due, not the
start of the week).

- A **closed** day (before today) is **successful** when every occurrence attributed to it was
  completed on time (not late). A late completion, a skip, a miss or an unresolved overdue task
  makes the day unsuccessful.
- Days with nothing attributed are **neutral**: they neither extend nor break a streak.
- A day whose only open items were delayed to a deadline that has not passed yet is
  **undecided** and treated as neutral until those items are resolved (so postponing does not
  instantly break a streak; completing on time later keeps it, missing it breaks it).
- **Current streak**: consecutive successful days walking back from yesterday, skipping neutral
  days, stopping at the first unsuccessful day. Today never counts because it is not closed.
- **Longest streak**: the longest such run over all history.

Tooltip: "Days where everything due was completed on time. Days with nothing due don't break a
streak. Today is counted once it's over."

## Task library

Lists occurrences (never cancelled ones). Filters combine with AND:

- **Text**: case-insensitive (ASCII letters) substring match on the occurrence's title as it was
  scheduled, the task's current title, the task notes and the category name. `%`, `_` and `\`
  are matched literally. Input is trimmed and limited to 200 characters.
- **Status**: pending = pending and deadline not passed; overdue = pending and deadline passed;
  delayed = delayed at least once (any outcome); completed / missed / skipped by outcome.
- **Category, frequency, priority, task**, **scheduled date** from/to, **completion date**
  from/to (productivity day of the completion).
- **Sorts** (ascending or descending; ties broken by occurrence id so paging is stable):
  scheduled date (default), created, completed (never-completed rows last), deadline
  (effective), priority (descending = urgent first), alphabetical (title, case-insensitive),
  number of delays, manual (section, then the task's display order).
- **Paging**: `page` is 0-based; `pageSize` defaults to 50 and is clamped to 1-200; `total` is
  the number of matching rows.

## Task detail

Task definition, schedule revisions, next scheduled date (from the engine), the **current**
occurrence (latest one whose period contains today, or that is still pending and actionable,
e.g. delayed from an earlier period), the 25 newest occurrences (cancelled excluded) plus the
total count (page further with the library's task filter), and up to 200 newest activity events.

## Performance

All range queries seek an index (`idx_occ_scheduled`, `idx_occ_deadline_day`,
`idx_occ_completed_day`, `idx_occ_task`, `idx_events_at`, `idx_occ_outcome_actionable`);
`query_plans_use_indexes` checks this with `EXPLAIN QUERY PLAN` on every test run. Results are
aggregated in SQL; the only query that touches all history is the streak scan, which returns one
small row per day rather than individual occurrences. Free-text library search necessarily scans
the occurrence table (`LIKE '%...%'` cannot use an index).

**Measured in a Linux cloud container** (4 vCPU, kernel 6.18, release build, file-backed DB in
WAL mode, page cache warm, time zone UTC), with 70 daily tasks x 730 days = 51,100
occurrences and 43,751 activity events. Median of 20 runs
(`cargo test -p slate-core --release -- --ignored perf --nocapture`):

| Query | Median |
|---|---|
| `overview_stats(Last30Days)` | 14.3 ms |
| `overview_stats(CurrentYear)` | 38.2 ms |
| `heatmap(365)` | 9.2 ms |
| `query_library` page 0, text search matching every row | 9.8 ms |
| `query_library` page 0, no filter, newest first | 1.9 ms |
| `query_library` status = missed, page 10 | 5.2 ms |
| `calendar_month` (current month) | 0.26 ms |
| `day_detail` (yesterday) | 0.29 ms |
| `recent_events(20)` | 0.03 ms |

Components: streak scan over all history 11.9 ms; per-day aggregation of 365 days 8.8 ms;
category breakdown of 365 days 9.9 ms. These numbers come from one machine and one synthetic
data set; desktop hardware will differ.

**Optional index proposal** (not in the schema): two covering indexes
`occurrences(deadline_day, outcome, completed_late, effective_deadline_utc)` and
`occurrences(scheduled_date, outcome, completed_late, delay_count, actionable_until_utc)` brought
the streak scan to 8.7 ms, the 365-day aggregation to 6.9 ms, `overview_stats(Last30Days)` to
10.1 ms, `overview_stats(CurrentYear)` to 32.4 ms and `heatmap(365)` to 6.8 ms in the same run. The gain is modest at this
data size, so they are not required.
