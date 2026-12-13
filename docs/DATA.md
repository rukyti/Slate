# Slate data: storage, backups, export and import

Everything here is implemented in `crates/slate-core/src/data/` (tests: `cargo test -p slate-core data::`).

## Where the data lives

Slate keeps one SQLite database, `slate.sqlite3`, in the per-user application data directory
that Tauri reports as `app_data_dir` for the identifier `app.slate.desktop`. It never lives in the install directory,
so updates and reinstalls do not overwrite it.

| OS | Database directory |
|----|--------------------|
| Windows | `%APPDATA%\app.slate.desktop\` (e.g. `C:\Users\<you>\AppData\Roaming\app.slate.desktop\`) |
| Linux | `~/.local/share/app.slate.desktop/` (or `$XDG_DATA_HOME/app.slate.desktop/`) |

The desktop shell decides where backups go (normally a `backups/` folder next to the database) and passes that
directory to every backup, restore and import call. Settings > Data has buttons to open both folders.

**The database is not encrypted.** Task titles, notes and history are stored as plain SQLite data, as are backups
and exports. Anyone who can read your user profile can read them. If you need encryption at rest, use full-disk
encryption (BitLocker, LUKS) or keep exports in an encrypted container. Slate never sends data anywhere. Data only
leaves the machine when you export it yourself.

## Journal mode (WAL)

The live database runs in WAL mode with `synchronous=NORMAL` (see `configure` in `db/mod.rs`):

- Readers never block the single writer, and a commit appends to the `-wal` file instead of rewriting pages, so
  the frequent small writes Slate makes (complete, delay, reorder) are cheap.
- `synchronous=NORMAL` is the documented safe pairing with WAL. Committed data survives an application crash. A
  power loss can lose the last few transactions but cannot corrupt the file.
- `wal_autocheckpoint=256` and `journal_size_limit=1 MiB` keep the `-wal` file small.

Because of WAL, `slate.sqlite3` alone is **not** a complete copy while Slate is running. Never copy it by hand.
Use a backup or an export.

On open, Slate runs `PRAGMA quick_check`. If that fails, it refuses to open the file rather than creating a new
empty database over it.

## Backups

**How:** `VACUUM INTO` writes a transactionally consistent snapshot of the committed state to a hidden temporary
file (`.slate-backup-<random>.tmp`) in the backup directory. Slate then switches the copy to a self-contained
rollback-journal database (no `-wal`/`-shm` sidecars), fsyncs it, atomically renames it to its final name and
fsyncs the directory. The live file is never copied byte for byte. If any step fails, the temporary file is
removed, so the backup folder never contains a partial backup under a real name.

**Names:** `slate-{auto|manual|safety}-YYYYMMDD-HHMMSS.sqlite3` (UTC). A second backup of the same kind within the
same second becomes `...-HHMMSS-2.sqlite3`, `-3`, and so on. Files that do not match this pattern are ignored when
listing.

**Kinds and retention:**

| Kind | Made when | Kept |
|------|-----------|------|
| `auto` | at most once per productivity day, only if data changed since the last auto backup, and only when Settings > Data > Automatic backups is on | newest *N* (Settings > Data > retention, 1-90, default 7) |
| `manual` | "Back up now" | never deleted automatically |
| `safety` | automatically before every restore and import | newest 5 |

Pruning only ever deletes files of the kind being pruned. A file that cannot be deleted is logged and left in place.

Bookkeeping lives in the `meta` table: `last_data_change_utc` (set by every mutation), `last_auto_backup_utc` and
`last_auto_backup_day`.

**Listing:** newest first (timestamp from the file name, then sequence). Size comes from the file system, and the
schema version is read by opening the file read-only. Unreadable files are still listed, with `schemaVersion: null`.

**Inspecting** (`inspect_backup`) opens the file **read-only** and requires all of the following:

1. a non-empty regular file that SQLite can read;
2. `PRAGMA integrity_check` = `ok`;
3. `user_version` between 1 and the schema version this build supports. A newer version gives an
   `unavailable` error ("update Slate first"). Version 0 means "not a Slate database";
4. the core tables exist (`categories`, `tasks`, `schedule_revisions`, `occurrences`, `activity_events`,
   `settings`, `meta`).

Corrupt and non-Slate files give a `format` error.

## Restore

1. The UI asks the user to confirm.
2. The chosen file is inspected (above). An invalid file is rejected before anything else happens. Restoring the
   live file onto itself is refused.
3. A `safety` backup of the current database is made. If that fails, the restore does not happen.
4. The backup's pages are copied into the live connection with SQLite's online backup API in a **single step**,
   which runs as one write transaction on the live database. If the copy fails part way (I/O error, disk full,
   interruption), SQLite rolls that transaction back and the live data is unchanged. A test interrupts a copy
   after a few pages and checks this.
5. Connection pragmas (WAL) are re-applied. Migrations run, so older-schema backups are upgraded. Settings are
   reloaded and `quick_check` is run. If any of these fail, the safety backup is copied back the same way and the
   error is returned, so the user ends up with exactly what they had before.
6. The data is marked changed, so the next auto backup captures the restored state.

The function returns the safety backup's info, so the UI can say "your previous data was saved as ...".

## JSON export (`slate-export`, version 1)

This is a complete, lossless, versioned copy of user data (except settings, see below). It is UTF-8 and
camelCase. Enum values are the same snake_case strings Slate stores. Instants are RFC 3339 UTC, and productivity
dates are `YYYY-MM-DD`.

```jsonc
{
  "format": "slate-export",
  "version": 1,
  "exportedUtc": "2026-12-12T12:00:00Z",
  "appVersion": "0.1.0",
  "schemaVersion": 1,
  "categories": [{ "name": "Work", "color": "#AABBCC", "createdUtc": "..." }],
  "tasks": [{
    "uuid": "…", "title": "…", "notes": "…", "section": "daily|weekly|monthly",
    "priority": 0,               // 0 low, 1 normal, 2 high, 3 urgent
    "category": "Work",          // name or null
    "displayOrder": 0, "archivedUtc": null, "createdUtc": "…", "updatedUtc": "…",
    "revisions": [{ "effectiveFrom": "2026-12-01", "active": true, "frequency": "daily|weekly|monthly|once",
                    "recurring": true, "weekdays": 0, "monthDay": null, "lastDayOfMonth": false,
                    "startDate": "…", "dueDate": null, "dueTime": "17:00", "reminderTime": null,
                    "titleSnapshot": "…", "createdUtc": "…" }],
    "occurrences": [{ "uuid": "…", "revisionEffectiveFrom": "2026-12-01", "titleSnapshot": "…",
                      "section": "…", "frequency": "…", "periodStart": "…", "periodEnd": "…",
                      "scheduledDate": "…", "timezone": "Europe/London",
                      "originalDeadlineUtc": "…", "effectiveDeadlineUtc": "…", "actionableUntilUtc": "…",
                      "deadlineDay": "…", "outcome": "pending|completed|skipped|missed|cancelled",
                      "completedUtc": null, "completedDay": null, "completedLate": false,
                      "skippedUtc": null, "skipReason": null, "delayCount": 0,
                      "resolvedUtc": null, "reminderUtc": null, "createdUtc": "…",
                      "events": [{ "kind": "delayed", "atUtc": "…", "payload": { } }] }],
    "events": [ /* task-level events not tied to an occurrence (created, edited, archived, ...) */ ]
  }],
  "schedule": { /* personal schedule, schema v2+ */ },
  "notes": [{                    // sticky notes, schema v3+ (absent in older exports)
    "contentHtml": "<div>…</div>",   // sanitised HTML subset (docs/NOTES.md)
    "color": "purple|yellow|green|pink|blue|grey", "alwaysOnTop": false,
    "archivedUtc": null, "createdUtc": "…", "updatedUtc": "…" }],
  "settings": { /* the app settings, for reference only */ }
}
```

- An occurrence refers to its schedule revision by `revisionEffectiveFrom`, which is unique per task, because
  database ids are not portable.
- The document is written inside one read transaction (a consistent snapshot), one task at a time. Only one
  task's revisions, occurrences and events are in memory at once.
- `ExportResult.rows` is the number of tasks exported.

## JSON import

Import merges a `slate-export` file into the current data. Safeguards:

- **Size:** files larger than 50 MB are rejected before they are read. The read is also capped, in case the file
  grows after the size check.
- **Strict parsing:** `format` must be `"slate-export"` and `version` must be `1`. Otherwise the import fails with
  a clear "not a Slate export" or "unsupported export version" error. Unknown fields at any level except
  `settings` are rejected, and missing fields are rejected.
- **Validation of every field before anything is written:** enum strings (section, frequency, outcome, event
  kind), dates, RFC 3339 instants (normalised to UTC), UUIDs, IANA time zones, `HH:MM` times, title and title
  snapshot 1-500 characters, notes and skip reason up to 10,000 characters, priority 0-3, weekdays 0-127, month
  day 1-31, category names 1-60 characters, colours `#RRGGBB`, `periodStart < periodEnd`, each task has at least
  one revision with unique `effectiveFrom`, occurrence revision references resolve, no duplicate task UUIDs in the
  file, and event payloads are at most 10 KB. Errors name the offending element (e.g.
  `tasks[3].occurrences[0]: outcome has unknown value "done"`) but never include titles or notes.
- **Safety backup:** after validation succeeds, file-backed stores get a `safety` backup before the first write.
- **One transaction:** any database error rolls back the whole import, including tasks that were already
  inserted.
- **Content is data only.** Nothing in the file is executed or interpreted. Every value is bound as an SQL
  parameter.

Merge rules:

| Item | Rule |
|------|------|
| Task | matched by `uuid`. If the task already exists, it is skipped entirely (counted in `tasksSkipped`), including its occurrences and events |
| Category | matched by name, case-insensitively. Otherwise it is created (`categoriesAdded`) |
| Revision | inserted with the new task |
| Occurrence | `INSERT … ON CONFLICT DO NOTHING`. An occurrence whose `uuid` already exists, or that duplicates `(task, scheduledDate)`, is skipped and reported in `warnings`. Only uniqueness conflicts are ignored; any other constraint failure aborts the import |
| Events | imported with their occurrence (only if that occurrence was inserted), plus task-level events |
| Note | `contentHtml` is re-sanitised (and limited to 200 KB) on import; the plain text is derived again. A note whose `createdUtc` and `contentHtml` match an existing note is skipped (reported in `warnings`). Imported notes are closed; window geometry is not exported |
| Settings | **never imported.** A warning says so |

Re-importing the same file is therefore idempotent: every task is reported as skipped and nothing changes.

## CSV export

CSV export writes one row per occurrence, excluding cancelled ones, ordered by scheduled date. It is meant for
spreadsheets and is not re-importable. Use JSON for that.

Columns: `task, section, frequency, scheduled_date, deadline, status, completed_utc, completed_late, delay_count,
skip_reason, priority, category, notes`

- `task` is the occurrence's title snapshot (the title as it was then). `notes`, `priority` and `category` are the
  task's current values.
- `deadline` is the effective deadline (after delays) as **local ISO 8601 with offset**, in the time zone the
  occurrence was scheduled in, e.g. `2026-12-12T17:00:00+00:00`. If the zone cannot be read, the stored UTC value
  is used instead.
- `status` is the stored outcome (`pending`, `completed`, `skipped`, `missed`). "Overdue" is a display state and
  is not exported.
- `completed_utc` is RFC 3339 UTC. `completed_late` is `true`/`false`. `priority` is `low|normal|high|urgent`.

Encoding: RFC 4180. Fields are separated by commas and lines end with CRLF. Fields containing `,` `"` CR or LF are
wrapped in double quotes, with embedded quotes doubled. The file is UTF-8 with a byte-order mark, so Excel detects
the encoding.

**Formula-injection protection:** any cell that starts with `=`, `+`, `-`, `@`, TAB or CR gets a single quote
(`'`) prepended, so spreadsheet applications show it as text instead of evaluating it. Example: a note
`=HYPERLINK(...)` is exported as `'=HYPERLINK(...)`. This changes the visible text of such cells by one leading
apostrophe. Numeric columns never start with these characters.

## Partial writes, disk full, permissions

- Every export goes to a hidden temporary file in the **same directory** as the target
  (`.<name>.<random>.tmp`). That file is flushed, fsynced and atomically renamed over the target. On any error the
  temporary file is deleted, so the target is either the complete new file or whatever was there before.
- Backups follow the same pattern (see above). Imports are transactional. Restores are a single backup-API
  transaction, with the safety backup as a fallback.
- Errors surface as `CoreError` with stable codes for the UI: `disk_full` (SQLite `SQLITE_FULL`, or an I/O
  `StorageFull`/`QuotaExceeded`/ENOSPC/`ERROR_DISK_FULL`), `permission` (permission denied), `io` (other file
  errors), `format` (invalid or foreign file), `unavailable` (backup from a newer Slate, or the database cannot be
  used).
