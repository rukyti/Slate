-- Schema v3: free-form sticky notes. Each open note is its own window labelled `note-<id>`;
-- its geometry lives in window_positions under that label. content_html holds the sanitised
-- HTML subset (notes/sanitize.rs); content_text is derived from it in Rust for search and
-- previews. AUTOINCREMENT so a deleted note's id (and window label) is never reused.

CREATE TABLE notes (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    content_html  TEXT NOT NULL DEFAULT '',
    content_text  TEXT NOT NULL DEFAULT '',
    color         TEXT NOT NULL DEFAULT 'purple'
                  CHECK (color IN ('purple','yellow','green','pink','blue','grey')),
    always_on_top INTEGER NOT NULL DEFAULT 0 CHECK (always_on_top IN (0,1)),
    open          INTEGER NOT NULL DEFAULT 0 CHECK (open IN (0,1)),
    archived_at   TEXT,                     -- RFC 3339 UTC; NULL = active
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);
CREATE INDEX idx_notes_archived ON notes(archived_at);
