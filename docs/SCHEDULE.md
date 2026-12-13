# Personal schedule: design notes

Commitments such as work shifts, reusable weekly templates, and deadline-conflict hints.
Code: `crates/slate-core/src/schedule/`, commands: `src-tauri/src/commands/schedule.rs`.

## Weeks and templates
- Weeks are keyed by their **ISO Monday**, whatever the week-start display setting.
- Resolution of a week: a `schedule_weeks` row wins (source `template` while it is an unedited
  copy of a template, `custom` once edited with `set_week_blocks` or after its template was
  deleted); otherwise the default template (`default`, block ids are null); otherwise `empty`.
  A customised week with no blocks is a deliberate "week off" and does not fall back.
- At most one default template (saving one as default clears the others in the same transaction).
- Template names: 1-60 characters, trimmed, unique ignoring case. Blocks: weekday 0 (Mon)..6,
  strict `HH:MM`, start != end, label 1-80 characters, at most 100 per template/week.
- `apply_template_to_weeks` copies blocks into 1-52 consecutive weeks; later template edits do
  not change those copies. `reset_week` removes the customisation.

## Time semantics
- Blocks are calendar-based: "Fri 07:00-15:00" is 07:00 local on that Friday, independent of the
  productivity-day reset time. `end <= start` runs into the next day; the block belongs to the
  date it starts on.
- Instants are resolved in the store's zone with `DayContext::resolve_local` (DST gaps move
  forward, folds take the earlier instant; an end is never before its start).

## Conflicts (`check_deadline`, `Occurrence.conflicts`)
Deadline `d` = local due date + due time (calendar time). Candidates are blocks starting on the
due date or the day before (overnight shifts).
- `overlaps`: `start <= d < end`.
- `tight`: not covering `d`, but ending within the 60 minutes before `d`, or starting within the
  60 minutes after it (due 08:30, work at 09:00).
- `same_day`: any other block starting on the due date. Date-only deadlines: every block on that
  date is `same_day`.
Sorted overlaps, tight, same_day. Messages never contain task text.

`Occurrence.conflicts` is filled in `widget_view` and `week_agenda` for pending occurrences that
are not yet overdue: timed deadlines use the effective deadline's local date/time; one-offs with a
due date but no time get `same_day` for their due day; deadlines that are just the end of a period
get none. Commitments are loaded once per call (per-week cache).

## Agenda and long-range tasks
`week_agenda`: the week's schedule, pending occurrences whose deadline date falls in the week
(calendar date for timed deadlines, productivity day otherwise), and `later`: pending one-offs due
after the week, soonest first, at most 20. One-off tasks with a far due date stay in their
section (as "from an earlier period" once that period ends) until the end of the due day, then
follow the missed-task behaviour.

## Export / import
The JSON export has an optional `schedule` section `{templates, weeks}`. Import merges templates
by name (existing names are kept; the file's default only applies when there is no local default)
and imports weeks only where the week is not customised locally. Older exports without the
section stay valid.
