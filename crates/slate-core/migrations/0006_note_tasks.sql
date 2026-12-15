-- Schema v6: every note shows the day's tasks above its text; this remembers whether that
-- section is expanded in each note's window.
ALTER TABLE notes ADD COLUMN tasks_open INTEGER NOT NULL DEFAULT 1 CHECK (tasks_open IN (0,1));
