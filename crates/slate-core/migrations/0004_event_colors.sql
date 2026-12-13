-- Schema v4: each schedule event (template or week block) has its own colour.
ALTER TABLE template_blocks ADD COLUMN color TEXT NOT NULL DEFAULT 'slate';
ALTER TABLE week_blocks ADD COLUMN color TEXT NOT NULL DEFAULT 'slate';
