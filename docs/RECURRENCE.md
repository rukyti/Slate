# Recurrence engine

How tasks turn into occurrences and how those get resolved. Code is in
`crates/slate-core/src/engine/`; the date rules themselves are in `recurrence.rs`, which is pure.

## Model

- **Task**: the long-lived definition (title, notes, section, priority, category, order, archived).
- **Schedule revision**: the task's schedule from `effective_from` (a productivity date, inclusive)
  until the next revision. `active = 0` marks a paused or archived interval. History is never
  rewritten: an edit adds a revision (or replaces one with the same date).
- **Occurrence**: one scheduled instance with its own title snapshot, period, deadlines and outcome
  (`pending | completed | skipped | missed | cancelled`). "Overdue" and "delayed" are derived for
  display, never stored. `UNIQUE(task_id, scheduled_date)` makes duplicate generation impossible.
- **Activity events**: an append-only log of everything that happens to a task.

## Productivity days

A productivity day D runs from `D + reset time` to `D+1 + reset time` in the local zone. With reset 07:00
an action at 03:00 on the 13th belongs to the 12th. Weeks (start day configurable, Monday by default)
and calendar months are made of productivity days, so they share the same boundary.
Around DST a time in the gap moves to the first valid instant after it, and in a fold the earlier
one wins, so days are 23 or 25 hours long and nothing is skipped or doubled.

A **due time earlier than the reset time** means the night after (reset 04:00, due 02:00 on the 12th =
02:00 on the 13th), so it still belongs to the same productivity day.

## What a schedule produces

| Frequency | Scheduled date(s) | Period | Default deadline |
|---|---|---|---|
| Daily | every day (or only selected weekdays, bit0 = Monday) | that day | end of that day |
| Weekly, no weekdays | `max(week start, start date)` | the week | end of the week |
| Weekly, weekdays | each selected weekday | the week | end of that weekday |
| Monthly, day N | day N clamped to the month length | the calendar month | end of that day |
| Monthly, last day | last day of the month | the calendar month | end of that day |
| Monthly, no day | `max(month start, start date)` | the calendar month | end of the month |
| One-off | start date | the section's period containing the start date | end of due date if set, otherwise end of the period |

- **Day 29/30/31 clamping**: a monthly day that does not exist in a month uses the month's last day
  (31 -> 30 in April, 28 in February, 29 in February of leap years such as 2028). "Last day of month"
  overrides a day number.
- **Start date** is a hard lower bound: specific days before it are not generated (monthly day 5 created
  on the 10th starts next month). Whole-period schedules start in the current period on the start date.
  Start dates are never earlier than the creation productivity day.
- **Due time**: the deadline is that wall-clock time on the scheduled day (whole-period schedules: on the
  last day of the period; one-off: on the due date, or the start date if there is no due date).
- **Reminder time**: wall-clock time on the scheduled day.
- `deadline_day` = productivity day that contains `original_deadline - 1s` (used for streaks).
- `actionable_until` = `max(start of the day after the period, end of the deadline's day)`. An occurrence is
  shown and can be acted on until then; afterwards it is resolved according to the missed behaviour.
- Recurrence off for a daily/weekly/monthly task is stored as a one-off in that section.

## Generation (reconcile)

`reconcile()` is idempotent and runs on startup, wake-up, day change and after settings changes.
For every non-archived task it creates the missing occurrences **whose period has started**
(`period_start <= today`): weekly weekday occurrences and monthly day-N occurrences therefore appear at
the start of their week/month. It respects revision intervals (none while paused/archived), never goes
before the first revision, and looks back at most 366 days (long inactivity). Generation is incremental
(after the latest existing occurrence); schedule edits, resume and restore regenerate from their
effective date explicitly. Whole-period schedules additionally never create a second occurrence in a
period that already has a non-cancelled one (e.g. paused and resumed mid-week).

- **App closed for days / sleep**: the next reconcile catches up.
- **Clock moved back**: nothing is duplicated or "un-missed"; the widget just shows the earlier day.
- **Time zone change**: picked up on the next call. Existing deadlines keep their UTC instants.

## Missed behaviour (settings.tasks.missed_behavior)

Applied to pending occurrences whose `actionable_until` has passed:

- **mark_missed** (default): outcome `missed`, `resolved_utc = actionable_until`, `missed` event.
- **carry_forward**: a recurring occurrence becomes missed only once a newer occurrence of the same task
  exists; one-off tasks stay pending (shown in the overdue group) until resolved.
- **keep_overdue**: nothing is missed automatically; old unresolved occurrences are grouped behind the
  section's expandable overdue row.

## Actions

Every action runs in one transaction, appends an event and records "data changed".

- **Complete** (pending only): `completed_utc = now`, `completed_day = productivity day of now`,
  `completed_late = now > effective deadline`. **Uncomplete** reverts to pending.
- **Skip** (optional reason <= 500 chars) / **unskip**.
- Reopening (uncomplete, unskip, correct to pending) keeps `actionable_until` at least at the end of
  today, so an ended occurrence is not missed again at the next reconcile.
- **Delay** (pending only), new effective deadline:
  1 hour / 3 hours = now + 1h / 3h; Tomorrow = due time on tomorrow's productivity day (end of tomorrow
  without a due time); Next week = the current deadline's day + 7 (same rule); Custom = any instant in
  the future, at most 2 years ahead. A delay must move the deadline later, otherwise it is rejected
  ("already due later"). `actionable_until` grows to the end of the new deadline's day, and never shrinks.
  The original deadline is kept. A delay past the period end keeps the occurrence alongside the next
  period's one (flagged `fromEarlierPeriod`); they are never merged. **Undo delay** reverts the most
  recent not-yet-undone delay from its event payload (repeatable).
- **Correct** (master window): set any outcome except cancelled. Correcting to completed records the
  occurrence as done on time (`completed_utc = min(now, deadline - 1s)`).

## Editing, pausing, archiving

- **This occurrence**: only that occurrence's title snapshot (and effective deadline when a due time is
  given). Other fields of the update are ignored for this scope.
- **This and future**: task fields change; pending occurrences on/after the anchor (the chosen
  occurrence's scheduled date, or today) take the new title. If the schedule or section changed, a
  revision is made effective from `max(anchor, latest revision date)`; *untouched* occurrences
  (pending, never delayed, no events) scheduled on/after it are deleted and regenerated. Completed and
  otherwise touched occurrences keep their snapshot: history never changes.
- **Pause**: inactive revision from today; untouched occurrences of the current and later periods are
  removed. **Resume**: active revision from today; generation restarts today. No occurrences exist for
  paused days.
- **Archive**: inactive revision from today; untouched occurrences from today on are deleted, the
  remaining pending ones become `cancelled` (excluded from statistics). **Restore**: active revision
  from today, still-actionable cancelled occurrences return to pending, generation restarts today.
- **Delete**: permanent, cascades to occurrences, events and delivery records.
- **Duplicate**: same title and definition, starts today.

## Widget

Per section: items whose period contains today (except missed/cancelled), plus pending occurrences of
earlier periods that are still actionable (delayed/carried) and earlier-period ones resolved today.
Pending occurrences past `actionable_until` form the separate overdue group. Order: manual order, then
scheduled date; with "completed at bottom" completed/skipped items go last. `completed/total` count
only the current period's items; skipped and cancelled are excluded from the total.

## Notifications

Nothing is sent when notifications are off or during quiet hours (which can wrap midnight).
Kinds: `reminder` (reminder time passed in the last 6h), `deadline` (within the lead time before
the effective deadline; a delay can notify once more), `overdue` (optional, once per
occurrence) and `daily_summary` (once a day, "N tasks today, M overdue"). Sent ones are recorded
in `reminder_deliveries`. Notifications show titles, never notes.

`next_wakeup()` is the earliest of these, the next day boundary, and any pending deadline or
`actionable_until`. The scheduler sleeps until then and reconciles.
