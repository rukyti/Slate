//! CSV export: one row per occurrence (cancelled occurrences excluded).
//!
//! RFC 4180: comma separated, CRLF line endings, fields containing `,` `"` CR or LF are
//! quoted and embedded quotes doubled. UTF-8 with a byte-order mark so Excel detects the
//! encoding. Formula-injection protection: any cell starting with `=`, `+`, `-`, `@`, TAB
//! or CR gets a leading `'` so spreadsheet applications treat it as text.
use std::io::Write;
use std::path::Path;

use chrono_tz::Tz;

use super::fsutil::AtomicFile;
use crate::db::Store;
use crate::error::CoreResult;
use crate::models::{ExportResult, Priority};
use crate::time::parse_utc;

pub(crate) const HEADER: &[&str] = &[
    "task",
    "section",
    "frequency",
    "scheduled_date",
    "deadline",
    "status",
    "completed_utc",
    "completed_late",
    "delay_count",
    "skip_reason",
    "priority",
    "category",
    "notes",
];

/// Neutralise cells a spreadsheet would interpret as a formula.
pub(crate) fn sanitize_cell(s: &str) -> std::borrow::Cow<'_, str> {
    match s.chars().next() {
        Some('=' | '+' | '-' | '@' | '\t' | '\r') => format!("'{s}").into(),
        _ => s.into(),
    }
}

/// RFC 4180 field encoding (after formula sanitising).
pub(crate) fn encode_cell(s: &str) -> String {
    let s = sanitize_cell(s);
    if s.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.into_owned()
    }
}

pub(crate) fn write_row<W: Write>(w: &mut W, cells: &[&str]) -> std::io::Result<()> {
    for (i, c) in cells.iter().enumerate() {
        if i > 0 {
            w.write_all(b",")?;
        }
        w.write_all(encode_cell(c).as_bytes())?;
    }
    w.write_all(b"\r\n")
}

/// Deadline as local ISO 8601 with offset in the zone the occurrence was scheduled in
/// (e.g. `2026-12-12T23:59:00+01:00`); falls back to the stored UTC value.
fn local_deadline(utc: &str, tz: &str) -> String {
    match (parse_utc(utc), tz.parse::<Tz>()) {
        (Ok(t), Ok(z)) => t
            .with_timezone(&z)
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
        _ => utc.to_string(),
    }
}

impl Store {
    pub(crate) fn export_csv_impl(&self, path: &Path) -> CoreResult<ExportResult> {
        let tx = self.conn.unchecked_transaction()?;
        let mut out = AtomicFile::create(path)?;
        out.write_all("\u{feff}".as_bytes())?;
        write_row(&mut out, HEADER)?;
        let mut st = tx.prepare(
            "SELECT o.title_snapshot, o.section, o.frequency, o.scheduled_date, o.effective_deadline_utc, o.timezone, o.outcome,
                    o.completed_utc, o.completed_late, o.delay_count, o.skip_reason, t.priority, c.name, t.notes
             FROM occurrences o JOIN tasks t ON t.id = o.task_id LEFT JOIN categories c ON c.id = t.category_id
             WHERE o.outcome <> 'cancelled'
             ORDER BY o.scheduled_date, o.section, t.display_order, o.id")?;
        let mut rows = st.query([])?;
        let mut n = 0u64;
        while let Some(r) = rows.next()? {
            let deadline = local_deadline(&r.get::<_, String>(4)?, &r.get::<_, String>(5)?);
            let completed: Option<String> = r.get(7)?;
            let late = if r.get::<_, i64>(8)? != 0 {
                "true"
            } else {
                "false"
            };
            let delays = r.get::<_, i64>(9)?.to_string();
            let skip: Option<String> = r.get(10)?;
            let priority = Priority::from_i64(r.get(11)?).as_str();
            let category: Option<String> = r.get(12)?;
            let (title, section, freq, sched, status, notes): (
                String,
                String,
                String,
                String,
                String,
                String,
            ) = (
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(6)?,
                r.get(13)?,
            );
            write_row(
                &mut out,
                &[
                    &title,
                    &section,
                    &freq,
                    &sched,
                    &deadline,
                    &status,
                    completed.as_deref().unwrap_or(""),
                    late,
                    &delays,
                    skip.as_deref().unwrap_or(""),
                    priority,
                    category.as_deref().unwrap_or(""),
                    &notes,
                ],
            )?;
            n += 1;
        }
        drop(rows);
        drop(st);
        drop(tx);
        let bytes = out.commit()?;
        Ok(ExportResult {
            path: path.to_string_lossy().into_owned(),
            bytes,
            rows: n,
        })
    }
}
