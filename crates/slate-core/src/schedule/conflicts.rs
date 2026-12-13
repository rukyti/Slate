//! Deadline-vs-commitment conflict rules (pure, no database access).
//!
//! For a deadline at instant `d` (local calendar date + due time):
//! - `Overlaps`: a commitment covers `d` (start <= d < end), including an overnight block
//!   that started the previous evening;
//! - `Tight`: a commitment does not cover `d` but takes up part of the hour before it
//!   (e.g. a shift ending at 07:30 for an 08:00 deadline) or starts within the hour after it
//!   (due 08:30, work at 09:00: the task has to be finished before leaving);
//! - `SameDay`: any other commitment starting on the due date.
//!
//! For a date-only deadline every commitment starting on that date is `SameDay`.
//! Messages never contain task text.
use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};

use crate::models::{Conflict, ConflictKind, ScheduleBlock};

use super::plan::hhmm;

/// Minutes around a deadline that count as "tight".
pub(crate) const TIGHT_MINUTES: i64 = 60;

fn span(b: &ScheduleBlock) -> String {
    format!("{} ({}\u{2013}{})", b.label, b.start, b.end)
}

fn rank(k: ConflictKind) -> u8 {
    match k {
        ConflictKind::Overlaps => 0,
        ConflictKind::Tight => 1,
        ConflictKind::SameDay => 2,
    }
}

/// The block runs during calendar date `date`: it starts that day, or it is an overnight
/// block from the day before that ends after midnight.
fn touches(b: &ScheduleBlock, date: NaiveDate) -> bool {
    b.date == date
        || (b.date + Duration::days(1) == date
            && b.end_utc > b.start_utc
            && b.end != "00:00"
            && b.end <= b.start)
}

/// `candidates` must contain the commitments starting on `date` and on the day before.
pub(crate) fn conflicts_for(
    candidates: &[ScheduleBlock],
    date: NaiveDate,
    deadline: Option<(DateTime<Utc>, NaiveTime)>,
) -> Vec<Conflict> {
    let mut out: Vec<Conflict> = Vec::new();
    for b in candidates {
        let c = match deadline {
            Some((d, t)) => {
                if b.start_utc <= d && d < b.end_utc {
                    Some((
                        ConflictKind::Overlaps,
                        format!(
                            "Due {} {} falls during {}",
                            hhmm(t),
                            date.format("%a"),
                            span(b)
                        ),
                    ))
                } else if b.start_utc < d && b.end_utc > d - Duration::minutes(TIGHT_MINUTES) {
                    Some((
                        ConflictKind::Tight,
                        format!("{} leaves little time before {}", span(b), hhmm(t)),
                    ))
                } else if b.start_utc > d && b.start_utc < d + Duration::minutes(TIGHT_MINUTES) {
                    Some((
                        ConflictKind::Tight,
                        format!("{} starts soon after {}", span(b), hhmm(t)),
                    ))
                } else if b.date == date {
                    Some((
                        ConflictKind::SameDay,
                        format!("You have {} that day", span(b)),
                    ))
                } else {
                    None
                }
            }
            None if touches(b, date) => Some((
                ConflictKind::SameDay,
                format!("You have {} that day", span(b)),
            )),
            None => None,
        };
        if let Some((kind, message)) = c {
            out.push(Conflict {
                kind,
                block: b.clone(),
                message,
            });
        }
    }
    out.sort_by(|a, b| {
        (rank(a.kind), a.block.start_utc, &a.block.label).cmp(&(
            rank(b.kind),
            b.block.start_utc,
            &b.block.label,
        ))
    });
    out
}
