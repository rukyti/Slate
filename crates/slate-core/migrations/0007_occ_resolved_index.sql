-- Serves the widget's "resolved today" lookup.
CREATE INDEX IF NOT EXISTS idx_occ_resolved ON occurrences(resolved_utc) WHERE resolved_utc IS NOT NULL;
