-- Schema v2: personal weekly schedule (commitments such as work shifts) and reusable templates.
-- Weeks are keyed by their ISO Monday regardless of the week-start display setting, so changing
-- that setting never re-maps stored weeks. Times are local wall-clock "HH:MM"; end <= start means
-- the block runs past midnight into the next day (night shifts).

CREATE TABLE schedule_templates (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(name) BETWEEN 1 AND 60),
    is_default  INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0,1)),
    created_utc TEXT NOT NULL,
    updated_utc TEXT NOT NULL
);
-- At most one default template.
CREATE UNIQUE INDEX idx_templates_one_default ON schedule_templates(is_default) WHERE is_default = 1;

CREATE TABLE template_blocks (
    id          INTEGER PRIMARY KEY,
    template_id INTEGER NOT NULL REFERENCES schedule_templates(id) ON DELETE CASCADE,
    weekday     INTEGER NOT NULL CHECK (weekday BETWEEN 0 AND 6), -- 0 = Monday
    start_time  TEXT NOT NULL,
    end_time    TEXT NOT NULL,
    label       TEXT NOT NULL CHECK (length(label) BETWEEN 1 AND 80)
);
CREATE INDEX idx_template_blocks ON template_blocks(template_id, weekday, start_time);

-- A row here means the week has its own explicit blocks (customised or copied from a template).
-- Weeks without a row use the default template, if any.
CREATE TABLE schedule_weeks (
    week_monday TEXT PRIMARY KEY,
    template_id INTEGER REFERENCES schedule_templates(id) ON DELETE SET NULL, -- source template, informational
    updated_utc TEXT NOT NULL
);

CREATE TABLE week_blocks (
    id          INTEGER PRIMARY KEY,
    week_monday TEXT NOT NULL REFERENCES schedule_weeks(week_monday) ON DELETE CASCADE,
    date        TEXT NOT NULL,            -- calendar date of the block start
    start_time  TEXT NOT NULL,
    end_time    TEXT NOT NULL,
    label       TEXT NOT NULL CHECK (length(label) BETWEEN 1 AND 80)
);
CREATE INDEX idx_week_blocks_date ON week_blocks(date, start_time);
