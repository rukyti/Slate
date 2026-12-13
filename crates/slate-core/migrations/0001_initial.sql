-- Slate schema v1.
-- Conventions:
--   *_utc   : RFC 3339 UTC instants ("2026-12-12T08:00:00Z").
--   *_date / *_day : productivity dates "YYYY-MM-DD" (local calendar, shifted by daily reset time).
--   Times of day: "HH:MM" local wall-clock time.

CREATE TABLE categories (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(name) BETWEEN 1 AND 60),
    color       TEXT,
    created_utc TEXT NOT NULL
);

-- Task definitions: the long-lived "responsibility".
CREATE TABLE tasks (
    id            INTEGER PRIMARY KEY,
    uuid          TEXT NOT NULL UNIQUE,
    title         TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 500),
    notes         TEXT NOT NULL DEFAULT '',
    section       TEXT NOT NULL CHECK (section IN ('daily','weekly','monthly')),
    priority      INTEGER NOT NULL DEFAULT 1 CHECK (priority BETWEEN 0 AND 3), -- 0 low,1 normal,2 high,3 urgent
    category_id   INTEGER REFERENCES categories(id) ON DELETE SET NULL,
    display_order INTEGER NOT NULL DEFAULT 0,
    archived_utc  TEXT,
    created_utc   TEXT NOT NULL,
    updated_utc   TEXT NOT NULL
);
CREATE INDEX idx_tasks_active ON tasks(archived_utc, section, display_order);

-- Schedule revisions: a task's schedule as of effective_from (inclusive) until the next revision.
-- active = 0 represents a paused/archived interval: no occurrences are generated in it.
CREATE TABLE schedule_revisions (
    id                INTEGER PRIMARY KEY,
    task_id           INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    effective_from    TEXT NOT NULL,              -- productivity date
    active            INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1)),
    frequency         TEXT NOT NULL CHECK (frequency IN ('daily','weekly','monthly','once')),
    recurring         INTEGER NOT NULL DEFAULT 1 CHECK (recurring IN (0,1)),
    weekdays          INTEGER NOT NULL DEFAULT 0 CHECK (weekdays BETWEEN 0 AND 127), -- bit0 = Monday
    month_day         INTEGER CHECK (month_day IS NULL OR month_day BETWEEN 1 AND 31),
    last_day_of_month INTEGER NOT NULL DEFAULT 0 CHECK (last_day_of_month IN (0,1)),
    start_date        TEXT NOT NULL,
    due_date          TEXT,                       -- one-off tasks only
    due_time          TEXT,                       -- HH:MM
    reminder_time     TEXT,                       -- HH:MM
    title_snapshot    TEXT NOT NULL,
    created_utc       TEXT NOT NULL,
    UNIQUE (task_id, effective_from)
);

-- Occurrences: one scheduled instance of a task. Never deleted when completed.
CREATE TABLE occurrences (
    id                     INTEGER PRIMARY KEY,
    uuid                   TEXT NOT NULL UNIQUE,
    task_id                INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    revision_id            INTEGER REFERENCES schedule_revisions(id) ON DELETE SET NULL,
    title_snapshot         TEXT NOT NULL,
    section                TEXT NOT NULL CHECK (section IN ('daily','weekly','monthly')),
    frequency              TEXT NOT NULL CHECK (frequency IN ('daily','weekly','monthly','once')),
    period_start           TEXT NOT NULL,         -- productivity date, inclusive
    period_end             TEXT NOT NULL,         -- productivity date, exclusive
    scheduled_date         TEXT NOT NULL,         -- productivity date the occurrence is "for"
    timezone               TEXT NOT NULL,         -- IANA zone used when scheduled
    original_deadline_utc  TEXT NOT NULL,
    effective_deadline_utc TEXT NOT NULL,
    actionable_until_utc   TEXT NOT NULL,         -- after this, unresolved => missed (depending on settings)
    deadline_day           TEXT NOT NULL,         -- productivity date containing the original deadline (streaks)
    outcome                TEXT NOT NULL DEFAULT 'pending'
                           CHECK (outcome IN ('pending','completed','skipped','missed','cancelled')),
    completed_utc          TEXT,
    completed_day          TEXT,                  -- productivity date of completion (activity stats)
    completed_late         INTEGER NOT NULL DEFAULT 0 CHECK (completed_late IN (0,1)),
    skipped_utc            TEXT,
    skip_reason            TEXT,
    delay_count            INTEGER NOT NULL DEFAULT 0,
    resolved_utc           TEXT,
    reminder_utc           TEXT,                  -- absolute time of optional reminder
    created_utc            TEXT NOT NULL,
    UNIQUE (task_id, scheduled_date)
);
CREATE INDEX idx_occ_scheduled ON occurrences(scheduled_date);
CREATE INDEX idx_occ_outcome_actionable ON occurrences(outcome, actionable_until_utc);
CREATE INDEX idx_occ_deadline_day ON occurrences(deadline_day);
CREATE INDEX idx_occ_completed_day ON occurrences(completed_day);
CREATE INDEX idx_occ_task ON occurrences(task_id, scheduled_date);
CREATE INDEX idx_occ_reminder ON occurrences(reminder_utc) WHERE reminder_utc IS NOT NULL AND outcome = 'pending';

-- Append-only activity log (delays, completions, skips, edits, ...).
CREATE TABLE activity_events (
    id            INTEGER PRIMARY KEY,
    task_id       INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    occurrence_id INTEGER REFERENCES occurrences(id) ON DELETE CASCADE,
    kind          TEXT NOT NULL,
    at_utc        TEXT NOT NULL,
    payload       TEXT NOT NULL DEFAULT '{}'  -- JSON
);
CREATE INDEX idx_events_occ ON activity_events(occurrence_id, at_utc);
CREATE INDEX idx_events_task ON activity_events(task_id, at_utc);
CREATE INDEX idx_events_at ON activity_events(at_utc);

CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL -- JSON
);

CREATE TABLE window_positions (
    label        TEXT PRIMARY KEY,
    x            INTEGER NOT NULL,
    y            INTEGER NOT NULL,
    width        INTEGER NOT NULL,
    height       INTEGER NOT NULL,
    monitor_name TEXT,
    scale_factor REAL NOT NULL DEFAULT 1.0,
    updated_utc  TEXT NOT NULL
);

CREATE TABLE reminder_deliveries (
    id            INTEGER PRIMARY KEY,
    occurrence_id INTEGER REFERENCES occurrences(id) ON DELETE CASCADE,
    kind          TEXT NOT NULL CHECK (kind IN ('reminder','deadline','overdue','daily_summary')),
    target_key    TEXT NOT NULL,      -- occurrence uuid, or productivity date for daily_summary
    delivered_utc TEXT NOT NULL,
    UNIQUE (kind, target_key)
);

-- Small key/value bookkeeping (last reconcile, last data change, last backup).
CREATE TABLE meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
