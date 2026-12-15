-- Schema v5: one-off events on a specific date (an exam, an appointment). They are laid over
-- whatever the week shows (default template, applied template or custom blocks), so editing,
-- resetting or re-applying a week never removes them.
CREATE TABLE schedule_events (
    id          INTEGER PRIMARY KEY,
    date        TEXT NOT NULL,            -- local calendar date of the event start
    start_time  TEXT NOT NULL,
    end_time    TEXT NOT NULL,            -- end <= start = past midnight
    label       TEXT NOT NULL CHECK (length(label) BETWEEN 1 AND 80),
    color       TEXT NOT NULL DEFAULT 'slate'
);
CREATE INDEX idx_schedule_events_date ON schedule_events(date, start_time);
