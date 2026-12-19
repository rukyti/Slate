# Data, backups, export and import

Code is in `crates/slate-core/src/data/` (tests: `cargo test -p slate-core data::`).

## The database

One SQLite file, `slate.sqlite3`, in the per-user app data folder (paths are in the README).
It's never in the install folder, so updates don't touch it. It is **not encrypted**.

It runs in WAL mode with `synchronous=NORMAL`, so committed data survives a crash and a power
cut can lose the last few writes but not corrupt the file. Because of WAL, don't copy
`slate.sqlite3` by hand while Slate is running; use a backup or an export.

On open Slate runs `PRAGMA quick_check`. If that fails it goes into recovery mode instead of
creating a fresh database over your file.

## Backups

A backup is `VACUUM INTO` a hidden temp file in the backup folder, switched to a plain
rollback-journal database, fsynced and renamed into place. A failed backup never leaves a
partial file under a real name.

Names: `slate-{auto|manual|safety}-YYYYMMDD-HHMMSS.sqlite3` (UTC, with `-2`, `-3` for clashes
in the same second).

| Kind | When | Kept |
|---|---|---|
| `auto` | once per day, only if something changed, if enabled | newest N (1-90, default 7) |
| `manual` | "Back up now" | forever |
| `safety` | before every restore and import | newest 5 |

## Restore

1. The file is opened read-only and checked: `integrity_check`, a known schema version (newer
   ones say "update Slate first") and the core tables.
2. A `safety` backup of the current data is made. No safety backup, no restore.
3. The backup is copied in with SQLite's online backup API in one step, so a failure part way
   leaves the live data as it was.
4. Migrations run (older backups get upgraded) and settings reload. If anything fails here the
   safety backup is put back.

## JSON export

`{"format": "slate-export", "version": 1, ...}` with categories, tasks (each with its schedule
revisions, occurrences and events), the schedule, notes and settings. Field names are camelCase,
instants are RFC 3339 UTC, days are `YYYY-MM-DD`. Occurrences point at their revision by
`revisionEffectiveFrom` because database ids aren't portable. It's written one task at a time
inside a single read transaction.

## JSON import

Import merges an export into your current data:

- Files over 50 MB are rejected. `format` and `version` must match; unknown or missing fields
  are rejected (except under `settings`).
- Every field is validated before anything is written. Errors say where the problem is
  (`tasks[3].occurrences[0]: outcome has unknown value "done"`) but never quote your text.
- A safety backup is made, then everything goes in one transaction.
- Tasks are matched by `uuid` and skipped if they already exist, so importing the same file
  twice changes nothing. Categories are matched by name. Notes are sanitised again and skipped
  if an identical one exists. Settings are never imported.

## CSV export

One row per occurrence (not cancelled), for spreadsheets. It can't be imported back.

Columns: `task, section, frequency, scheduled_date, deadline, status, completed_utc,
completed_late, delay_count, skip_reason, priority, category, notes`

RFC 4180, CRLF, UTF-8 with a BOM so Excel gets the encoding right. Any cell starting with `=`,
`+`, `-`, `@`, tab or CR gets a leading `'` so spreadsheets don't run it as a formula.

## Writes and errors

Exports go to a temp file in the same folder and are renamed over the target, so you get
either the whole new file or the old one. Errors come back with stable codes: `disk_full`,
`permission`, `io`, `format`, `unavailable`.
