# Statistics

How the numbers on the dashboard are worked out. All of it is read-only SQL in
`crates/slate-core/src/queries/`, built from stored occurrences and the activity log.

## Days and ranges

A day starts at your reset time (Settings), so with a 07:00 reset something done at 03:00 on
the 13th counts for the 12th. Weeks start on your chosen day. Ranges are inclusive: today,
yesterday, last 7 / 30 days, current week / month / year, or custom (up to 3660 days).

## Counting

An occurrence counts in the range of its **original scheduled date**, even if it was delayed
or done later. Cancelled occurrences are ignored everywhere, and future ones don't exist yet.

| Metric | Meaning |
|---|---|
| Scheduled | everything due in the range |
| Completed | done, whenever it was done |
| On time / late | done before / after the deadline (including any delay you set) |
| Skipped, missed | count as not completed |
| Delayed | postponed at least once |
| Overdue now | pending and past the deadline, across all dates |
| Completion % | completed / scheduled, or "-" when nothing was due |
| Provisional | the range isn't over yet, so the numbers can still change |

The daily series is by scheduled date (last 366 days at most). The weekly trend only counts
days inside the range, so the first and last weeks can be partial. **Activity** is separate:
it's by the day you actually completed things. Categories use the task's current category.

## Streaks

Each occurrence belongs to the day its deadline falls on. A finished day is a success when
everything on it was done on time. Days with nothing due don't count either way, and a day
whose only open items were delayed to a later deadline waits until those are resolved. Today
never counts until it's over.

## Library

Lists occurrences (never cancelled). Text search is a case-insensitive substring match over the
title, the task's current title, notes and category. Filters combine with AND, every sort
breaks ties by id so paging is stable, and page size is 1-200 (default 50).

## Speed

Every range query uses an index; `query_plans_use_indexes` checks that with
`EXPLAIN QUERY PLAN` on each test run. Free-text search has to scan, which is fine at the sizes
Slate deals with. The `perf` test (see [PERFORMANCE.md](PERFORMANCE.md)) times the main queries
on a two-year history.
