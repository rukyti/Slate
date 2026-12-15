//! Validation, storage helpers and materialisation of schedule blocks into concrete
//! commitments. Everything here works on calendar dates (not productivity days): a block
//! "Fri 07:00-15:00" is resolved at 07:00 local on that Friday, whatever the reset time.
use std::collections::HashMap;

use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{CoreError, CoreResult};
use crate::models::{
    BlockInput, EventColor, Id, ScheduleBlock, ScheduleTemplate, TemplateBlock, WeekSource,
};
use crate::time::{fmt_date, parse_date, parse_hhmm, DayContext};

pub(crate) const MAX_NAME: usize = 60;
pub(crate) const MAX_LABEL: usize = 80;
pub(crate) const MAX_BLOCKS: usize = 100;
pub(crate) const MAX_WEEKS: u32 = 52;
pub(crate) const MAX_RANGE_DAYS: i64 = 400;

/// ISO Monday of the week containing `d` (independent of the week-start display setting).
pub(crate) fn iso_monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

pub(crate) fn weekday_of(d: NaiveDate) -> u8 {
    d.weekday().num_days_from_monday() as u8
}

pub(crate) fn hhmm(t: NaiveTime) -> String {
    t.format("%H:%M").to_string()
}

fn time_field(s: &str, field: &str) -> CoreResult<NaiveTime> {
    let s = s.trim();
    // Strict "HH:MM" (chrono alone would also accept "8:00").
    let ok = s.len() == 5 && s.as_bytes()[2] == b':';
    ok.then(|| parse_hhmm(s))
        .flatten()
        .ok_or_else(|| CoreError::invalid(format!("{field} must be HH:MM")))
}

pub(crate) fn validate_name(name: &str) -> CoreResult<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > MAX_NAME {
        return Err(CoreError::invalid(format!(
            "template name must be 1-{MAX_NAME} characters"
        )));
    }
    Ok(n.to_string())
}

/// Validate and normalise one block (trimmed label, "HH:MM" times).
pub(crate) fn validate_block(b: BlockInput) -> CoreResult<BlockInput> {
    if b.weekday > 6 {
        return Err(CoreError::invalid(
            "weekday must be 0 (Monday) to 6 (Sunday)",
        ));
    }
    let start = time_field(&b.start, "start time")?;
    let end = time_field(&b.end, "end time")?;
    if start == end {
        return Err(CoreError::invalid(
            "a block must not start and end at the same time",
        ));
    }
    let label = b.label.trim();
    if label.is_empty() || label.chars().count() > MAX_LABEL {
        return Err(CoreError::invalid(format!(
            "block label must be 1-{MAX_LABEL} characters"
        )));
    }
    Ok(BlockInput {
        weekday: b.weekday,
        start: hhmm(start),
        end: hhmm(end),
        label: label.to_string(),
        color: b.color,
    })
}

/// Validate and normalise blocks, sorted by weekday and start.
pub(crate) fn validate_blocks(blocks: Vec<BlockInput>) -> CoreResult<Vec<BlockInput>> {
    if blocks.len() > MAX_BLOCKS {
        return Err(CoreError::invalid(format!(
            "at most {MAX_BLOCKS} blocks are allowed"
        )));
    }
    let mut out = blocks
        .into_iter()
        .map(validate_block)
        .collect::<CoreResult<Vec<_>>>()?;
    out.sort_by(|a, b| (a.weekday, &a.start, &a.end).cmp(&(b.weekday, &b.start, &b.end)));
    Ok(out)
}

/// A block on a concrete calendar date, before resolution to instants.
#[derive(Debug, Clone)]
pub(crate) struct RawBlock {
    pub id: Option<Id>,
    pub event_id: Option<Id>,
    pub date: NaiveDate,
    pub start: String,
    pub end: String,
    pub label: String,
    pub color: EventColor,
}

/// Stored colour text to `EventColor` (unknown values fall back to the default).
pub(crate) fn color_of(s: &str) -> EventColor {
    EventColor::parse(s).unwrap_or_default()
}

impl RawBlock {
    /// True when the block runs past midnight into the next calendar day.
    pub fn overnight(&self) -> bool {
        match (parse_hhmm(&self.start), parse_hhmm(&self.end)) {
            (Some(s), Some(e)) => e <= s && e != NaiveTime::MIN,
            _ => false,
        }
    }

    pub fn resolve(&self, ctx: &DayContext) -> ScheduleBlock {
        // Stored values are validated; fall back to midnight defensively.
        let st = parse_hhmm(&self.start).unwrap_or(NaiveTime::MIN);
        let et = parse_hhmm(&self.end).unwrap_or(NaiveTime::MIN);
        let end_date = if et <= st {
            self.date + Duration::days(1)
        } else {
            self.date
        };
        let start_utc = ctx.resolve_local(self.date.and_time(st));
        // Never let a DST gap produce an end before the start.
        let end_utc = ctx.resolve_local(end_date.and_time(et)).max(start_utc);
        ScheduleBlock {
            id: self.id,
            event_id: self.event_id,
            date: self.date,
            weekday: weekday_of(self.date),
            start: self.start.clone(),
            end: self.end.clone(),
            label: self.label.clone(),
            color: self.color,
            start_utc,
            end_utc,
        }
    }
}

// ---------------------------------------------------------------- templates (storage)

pub(crate) fn load_template_blocks(conn: &Connection, id: Id) -> CoreResult<Vec<TemplateBlock>> {
    let mut st = conn.prepare_cached(
        "SELECT id, weekday, start_time, end_time, label, color FROM template_blocks
          WHERE template_id = ?1 ORDER BY weekday, start_time, end_time, id",
    )?;
    let rows = st.query_map([id], |r| {
        Ok(TemplateBlock {
            id: r.get(0)?,
            weekday: r.get(1)?,
            start: r.get(2)?,
            end: r.get(3)?,
            label: r.get(4)?,
            color: color_of(&r.get::<_, String>(5)?),
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn load_template(conn: &Connection, id: Id) -> CoreResult<Option<ScheduleTemplate>> {
    let head: Option<(String, bool)> = conn
        .query_row(
            "SELECT name, is_default FROM schedule_templates WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((name, is_default)) = head else {
        return Ok(None);
    };
    Ok(Some(ScheduleTemplate {
        id,
        name,
        is_default,
        blocks: load_template_blocks(conn, id)?,
    }))
}

pub(crate) fn default_template(conn: &Connection) -> CoreResult<Option<ScheduleTemplate>> {
    let id: Option<Id> = conn
        .query_row(
            "SELECT id FROM schedule_templates WHERE is_default = 1",
            [],
            |r| r.get(0),
        )
        .optional()?;
    match id {
        Some(id) => load_template(conn, id),
        None => Ok(None),
    }
}

/// Id of another template whose name equals `name` ignoring case (Unicode-aware).
pub(crate) fn name_taken(conn: &Connection, name: &str, except: Option<Id>) -> CoreResult<bool> {
    let lower = name.to_lowercase();
    let mut st = conn.prepare_cached("SELECT id, name FROM schedule_templates")?;
    let rows = st.query_map([], |r| Ok((r.get::<_, Id>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (id, n) = row?;
        if Some(id) != except && n.to_lowercase() == lower {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn insert_template_blocks(
    conn: &Connection,
    template_id: Id,
    blocks: &[BlockInput],
) -> CoreResult<()> {
    let mut st = conn.prepare_cached(
        "INSERT INTO template_blocks(template_id, weekday, start_time, end_time, label, color) VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for b in blocks {
        st.execute(params![
            template_id,
            b.weekday,
            b.start,
            b.end,
            b.label,
            b.color.as_str()
        ])?;
    }
    Ok(())
}

/// Replace a week's explicit blocks and mark it customised (`template_id` = source template).
pub(crate) fn write_week(
    conn: &Connection,
    monday: NaiveDate,
    template_id: Option<Id>,
    blocks: &[BlockInput],
    now: &str,
) -> CoreResult<()> {
    let m = fmt_date(monday);
    conn.execute(
        "INSERT INTO schedule_weeks(week_monday, template_id, updated_utc) VALUES(?1, ?2, ?3)
         ON CONFLICT(week_monday) DO UPDATE SET template_id = excluded.template_id, updated_utc = excluded.updated_utc",
        params![m, template_id, now],
    )?;
    conn.execute("DELETE FROM week_blocks WHERE week_monday = ?1", [&m])?;
    let mut st = conn.prepare_cached(
        "INSERT INTO week_blocks(week_monday, date, start_time, end_time, label, color) VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for b in blocks {
        let date = monday + Duration::days(b.weekday as i64);
        st.execute(params![
            m,
            fmt_date(date),
            b.start,
            b.end,
            b.label,
            b.color.as_str()
        ])?;
    }
    Ok(())
}

// ---------------------------------------------------------------- one-off events (storage)

/// One-off events starting on dates in [from, to].
pub(crate) fn load_events(
    conn: &Connection,
    from: NaiveDate,
    to: NaiveDate,
) -> CoreResult<Vec<RawBlock>> {
    let mut st = conn.prepare_cached(
        "SELECT id, date, start_time, end_time, label, color FROM schedule_events
          WHERE date BETWEEN ?1 AND ?2 ORDER BY date, start_time, end_time, id",
    )?;
    let rows = st.query_map([fmt_date(from), fmt_date(to)], |r| {
        Ok((
            r.get::<_, Id>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, date, start, end, label, color) = row?;
        out.push(RawBlock {
            id: None,
            event_id: Some(id),
            date: parse_date(&date)?,
            start,
            end,
            label,
            color: color_of(&color),
        });
    }
    Ok(out)
}

/// Insert a validated event (`b.weekday` is ignored; the date decides). Returns its id.
pub(crate) fn insert_event(conn: &Connection, date: NaiveDate, b: &BlockInput) -> CoreResult<Id> {
    conn.prepare_cached(
        "INSERT INTO schedule_events(date, start_time, end_time, label, color) VALUES(?1, ?2, ?3, ?4, ?5)",
    )?
    .execute(params![fmt_date(date), b.start, b.end, b.label, b.color.as_str()])?;
    Ok(conn.last_insert_rowid())
}

// ---------------------------------------------------------------- planner

/// Raw (unresolved) content of one week.
#[derive(Debug, Clone)]
pub(crate) struct RawWeek {
    pub source: WeekSource,
    pub template_id: Option<Id>,
    pub template_name: Option<String>,
    pub blocks: Vec<RawBlock>,
}

/// Resolves weeks (customised rows, else the default template) with per-call caching, so a
/// query touching many occurrences loads each week at most once.
pub(crate) struct Planner<'a> {
    conn: &'a Connection,
    pub ctx: DayContext,
    default: Option<ScheduleTemplate>,
    weeks: HashMap<NaiveDate, RawWeek>,
}

impl<'a> Planner<'a> {
    pub fn new(conn: &'a Connection, ctx: DayContext) -> CoreResult<Self> {
        Ok(Self {
            conn,
            ctx,
            default: default_template(conn)?,
            weeks: HashMap::new(),
        })
    }

    /// The week's own content plus the one-off events dated inside it.
    fn load_week(&self, monday: NaiveDate) -> CoreResult<RawWeek> {
        let mut week = self.load_base_week(monday)?;
        week.blocks
            .extend(load_events(self.conn, monday, monday + Duration::days(6))?);
        Ok(week)
    }

    fn load_base_week(&self, monday: NaiveDate) -> CoreResult<RawWeek> {
        let m = fmt_date(monday);
        let row: Option<(Option<Id>, Option<String>)> = self
            .conn
            .query_row(
                "SELECT w.template_id, t.name FROM schedule_weeks w
                   LEFT JOIN schedule_templates t ON t.id = w.template_id WHERE w.week_monday = ?1",
                [&m],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((template_id, template_name)) = row {
            let mut st = self.conn.prepare_cached(
                "SELECT id, date, start_time, end_time, label, color FROM week_blocks
                  WHERE week_monday = ?1 ORDER BY date, start_time, end_time, id",
            )?;
            let rows = st.query_map([&m], |r| {
                Ok((
                    r.get::<_, Id>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })?;
            let mut blocks = Vec::new();
            for row in rows {
                let (id, date, start, end, label, color) = row?;
                blocks.push(RawBlock {
                    id: Some(id),
                    event_id: None,
                    date: parse_date(&date)?,
                    start,
                    end,
                    label,
                    color: color_of(&color),
                });
            }
            let source = if template_id.is_some() {
                WeekSource::Template
            } else {
                WeekSource::Custom
            };
            return Ok(RawWeek {
                source,
                template_id,
                template_name,
                blocks,
            });
        }
        Ok(match &self.default {
            Some(t) => RawWeek {
                source: WeekSource::Default,
                template_id: Some(t.id),
                template_name: Some(t.name.clone()),
                blocks: t
                    .blocks
                    .iter()
                    .map(|b| RawBlock {
                        id: None,
                        event_id: None,
                        date: monday + Duration::days(b.weekday as i64),
                        start: b.start.clone(),
                        end: b.end.clone(),
                        label: b.label.clone(),
                        color: b.color,
                    })
                    .collect(),
            },
            None => RawWeek {
                source: WeekSource::Empty,
                template_id: None,
                template_name: None,
                blocks: Vec::new(),
            },
        })
    }

    pub fn week(&mut self, any_day: NaiveDate) -> CoreResult<&RawWeek> {
        let monday = iso_monday(any_day);
        if !self.weeks.contains_key(&monday) {
            let w = self.load_week(monday)?;
            self.weeks.insert(monday, w);
        }
        Ok(&self.weeks[&monday])
    }

    /// Resolved commitments starting on calendar date `d`, sorted by start.
    pub fn blocks_on(&mut self, d: NaiveDate) -> CoreResult<Vec<ScheduleBlock>> {
        let ctx = self.ctx;
        let mut v: Vec<ScheduleBlock> = self
            .week(d)?
            .blocks
            .iter()
            .filter(|b| b.date == d)
            .map(|b| b.resolve(&ctx))
            .collect();
        sort_blocks(&mut v);
        Ok(v)
    }

    /// Resolved commitments that run during calendar date `d`: those starting on `d` plus
    /// overnight ones from the day before that end after midnight (e.g. Sun 20:00-Mon 09:00
    /// shows on Monday too). Sorted by start.
    pub fn blocks_during(&mut self, d: NaiveDate) -> CoreResult<Vec<ScheduleBlock>> {
        let ctx = self.ctx;
        let prev = d - Duration::days(1);
        let mut v: Vec<ScheduleBlock> = self
            .week(prev)?
            .blocks
            .iter()
            .filter(|b| b.date == prev && b.overnight())
            .map(|b| b.resolve(&ctx))
            .collect();
        v.extend(self.blocks_on(d)?);
        sort_blocks(&mut v);
        Ok(v)
    }

    /// Resolved commitments starting on dates in [from, to], sorted by start.
    pub fn between(&mut self, from: NaiveDate, to: NaiveDate) -> CoreResult<Vec<ScheduleBlock>> {
        let ctx = self.ctx;
        let mut out = Vec::new();
        let mut monday = iso_monday(from);
        while monday <= to {
            out.extend(
                self.week(monday)?
                    .blocks
                    .iter()
                    .filter(|b| b.date >= from && b.date <= to)
                    .map(|b| b.resolve(&ctx)),
            );
            monday += Duration::days(7);
        }
        sort_blocks(&mut out);
        Ok(out)
    }
}

pub(crate) fn sort_blocks(v: &mut [ScheduleBlock]) {
    v.sort_by(|a, b| {
        (a.start_utc, a.end_utc, &a.label, a.id).cmp(&(b.start_utc, b.end_utc, &b.label, b.id))
    });
}
