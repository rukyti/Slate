//! Personal weekly schedule (commitments like work shifts), reusable templates and
//! deadline-conflict detection. Design notes: `docs/SCHEDULE.md`.
//!
//! Weeks are keyed by their ISO Monday. A week with a `schedule_weeks` row uses its own
//! blocks (source `template` while it is an unedited copy of a template, `custom` otherwise);
//! any other week uses the default template (`default`) or has no commitments (`empty`).
//! Commitments are calendar-based: "Fri 07:00-15:00" is 07:00 local on that Friday, whatever
//! the productivity-day reset time.
mod conflicts;
mod plan;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use chrono::{Duration, NaiveDate, NaiveTime, Timelike};
use rusqlite::params;

use crate::db::Store;
use crate::error::{CoreError, CoreResult};
use crate::models::*;
use crate::time::{fmt_date, fmt_utc, parse_hhmm, DayContext};

pub(crate) use conflicts::conflicts_for;
use plan::*;
pub(crate) use plan::{
    insert_event, insert_template_blocks, iso_monday, load_template_blocks as template_blocks,
    name_taken, validate_block, validate_blocks, validate_name, write_week, Planner,
};

/// Most `later` entries in a week agenda.
const MAX_LATER: usize = 20;

impl Store {
    pub fn list_templates(&self) -> CoreResult<Vec<ScheduleTemplate>> {
        let ids: Vec<Id> = {
            let mut st = self.conn.prepare_cached(
                "SELECT id FROM schedule_templates ORDER BY name COLLATE NOCASE, id",
            )?;
            let rows = st.query_map([], |r| r.get(0))?;
            rows.collect::<Result<_, _>>()?
        };
        ids.into_iter()
            .filter_map(|id| load_template(&self.conn, id).transpose())
            .collect()
    }

    /// Create (id None) or replace (id Some) a template and its blocks. `is_default` true clears the flag elsewhere.
    pub fn save_template(
        &mut self,
        id: Option<Id>,
        name: String,
        blocks: Vec<BlockInput>,
        is_default: bool,
    ) -> CoreResult<ScheduleTemplate> {
        let name = validate_name(&name)?;
        let blocks = validate_blocks(blocks)?;
        let now = fmt_utc(self.now());
        let tx = self.conn.transaction()?;
        if let Some(id) = id {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM schedule_templates WHERE id = ?1)",
                [id],
                |r| r.get(0),
            )?;
            if !exists {
                return Err(CoreError::not_found("template"));
            }
        }
        if name_taken(&tx, &name, id)? {
            return Err(CoreError::Conflict(
                "a template with this name already exists".into(),
            ));
        }
        if is_default {
            tx.execute(
                "UPDATE schedule_templates SET is_default = 0 WHERE is_default = 1 AND id IS NOT ?1",
                [id],
            )?;
        }
        let id = match id {
            Some(id) => {
                tx.execute(
                    "UPDATE schedule_templates SET name = ?1, is_default = ?2, updated_utc = ?3 WHERE id = ?4",
                    params![name, is_default, now, id],
                )?;
                tx.execute("DELETE FROM template_blocks WHERE template_id = ?1", [id])?;
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO schedule_templates(name, is_default, created_utc, updated_utc) VALUES(?1, ?2, ?3, ?3)",
                    params![name, is_default, now],
                )?;
                tx.last_insert_rowid()
            }
        };
        insert_template_blocks(&tx, id, &blocks)?;
        let saved = load_template(&tx, id)?.ok_or_else(|| CoreError::not_found("template"))?;
        tx.commit()?;
        self.mark_data_changed()?;
        Ok(saved)
    }

    /// Weeks copied from the template keep their blocks and become customised weeks.
    pub fn delete_template(&mut self, id: Id) -> CoreResult<()> {
        let tx = self.conn.transaction()?;
        let n = tx.execute("DELETE FROM schedule_templates WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(CoreError::not_found("template"));
        }
        tx.commit()?;
        self.mark_data_changed()?;
        Ok(())
    }

    /// `week_of`: any date in the week; normalised to its ISO Monday.
    pub fn week_schedule(&self, week_of: NaiveDate) -> CoreResult<WeekSchedule> {
        let mut p = Planner::new(&self.conn, self.ctx())?;
        week_from_planner(&mut p, week_of)
    }

    /// Replace the week's blocks with explicit ones (customised week). weekday is relative to Monday.
    pub fn set_week_blocks(
        &mut self,
        week_of: NaiveDate,
        blocks: Vec<BlockInput>,
    ) -> CoreResult<WeekSchedule> {
        let blocks = validate_blocks(blocks)?;
        let now = fmt_utc(self.now());
        let tx = self.conn.transaction()?;
        write_week(&tx, iso_monday(week_of), None, &blocks, &now)?;
        tx.commit()?;
        self.mark_data_changed()?;
        self.week_schedule(week_of)
    }

    pub fn apply_template_to_week(
        &mut self,
        week_of: NaiveDate,
        template_id: Id,
    ) -> CoreResult<WeekSchedule> {
        let mut v = self.apply_template_to_weeks(week_of, 1, template_id)?;
        Ok(v.remove(0))
    }

    /// Apply a template to `weeks` consecutive weeks starting at `week_of` (1..=52).
    pub fn apply_template_to_weeks(
        &mut self,
        week_of: NaiveDate,
        weeks: u32,
        template_id: Id,
    ) -> CoreResult<Vec<WeekSchedule>> {
        if !(1..=MAX_WEEKS).contains(&weeks) {
            return Err(CoreError::invalid(format!(
                "weeks must be between 1 and {MAX_WEEKS}"
            )));
        }
        let now = fmt_utc(self.now());
        let first = iso_monday(week_of);
        let tx = self.conn.transaction()?;
        let t = load_template(&tx, template_id)?.ok_or_else(|| CoreError::not_found("template"))?;
        let blocks: Vec<BlockInput> = t
            .blocks
            .iter()
            .map(|b| BlockInput {
                weekday: b.weekday,
                start: b.start.clone(),
                end: b.end.clone(),
                label: b.label.clone(),
                color: b.color,
            })
            .collect();
        for i in 0..weeks {
            write_week(
                &tx,
                first + Duration::weeks(i as i64),
                Some(t.id),
                &blocks,
                &now,
            )?;
        }
        tx.commit()?;
        self.mark_data_changed()?;
        let mut p = Planner::new(&self.conn, self.ctx())?;
        (0..weeks)
            .map(|i| week_from_planner(&mut p, first + Duration::weeks(i as i64)))
            .collect()
    }

    /// Forget the week's customisation so it falls back to the default template.
    pub fn reset_week(&mut self, week_of: NaiveDate) -> CoreResult<WeekSchedule> {
        let tx = self.conn.transaction()?;
        let n = tx.execute(
            "DELETE FROM schedule_weeks WHERE week_monday = ?1",
            [fmt_date(iso_monday(week_of))],
        )?;
        tx.commit()?;
        if n > 0 {
            self.mark_data_changed()?;
        }
        self.week_schedule(week_of)
    }

    pub fn save_week_as_template(
        &mut self,
        week_of: NaiveDate,
        name: String,
    ) -> CoreResult<ScheduleTemplate> {
        let week = self.week_schedule(week_of)?;
        // One-off events belong to their date, not to a typical week.
        let blocks = week
            .blocks
            .into_iter()
            .filter(|b| b.event_id.is_none())
            .map(|b| BlockInput {
                weekday: b.weekday,
                start: b.start,
                end: b.end,
                label: b.label,
                color: b.color,
            })
            .collect();
        self.save_template(None, name, blocks, false)
    }

    /// Add a one-off event on `date` (end <= start = past midnight). It shows on top of
    /// whatever that week uses and survives week edits, resets and applied templates.
    pub fn add_event(
        &mut self,
        date: NaiveDate,
        start: String,
        end: String,
        label: String,
        color: EventColor,
    ) -> CoreResult<ScheduleBlock> {
        let b = validate_block(BlockInput {
            weekday: weekday_of(date),
            start,
            end,
            label,
            color,
        })?;
        let tx = self.conn.transaction()?;
        let id = insert_event(&tx, date, &b)?;
        tx.commit()?;
        self.mark_data_changed()?;
        let raw = RawBlock {
            id: None,
            event_id: Some(id),
            date,
            start: b.start,
            end: b.end,
            label: b.label,
            color: b.color,
        };
        Ok(raw.resolve(&self.ctx()))
    }

    pub fn delete_event(&mut self, id: Id) -> CoreResult<()> {
        let n = self
            .conn
            .execute("DELETE FROM schedule_events WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(CoreError::not_found("event"));
        }
        self.mark_data_changed()?;
        Ok(())
    }

    /// Concrete commitments starting on dates in [from, to] (max 400 days).
    pub fn commitments_between(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> CoreResult<Vec<ScheduleBlock>> {
        if from > to {
            return Err(CoreError::invalid("range start must not be after its end"));
        }
        if (to - from).num_days() > MAX_RANGE_DAYS {
            return Err(CoreError::invalid(format!(
                "range must be at most {MAX_RANGE_DAYS} days"
            )));
        }
        Planner::new(&self.conn, self.ctx())?.between(from, to)
    }

    /// Conflicts for a prospective deadline (used live by the task editor). `due_time` None = date-only deadline.
    pub fn check_deadline(
        &self,
        date: NaiveDate,
        due_time: Option<String>,
    ) -> CoreResult<Vec<Conflict>> {
        let time = match due_time.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(s) => {
                Some(parse_hhmm(s).ok_or_else(|| CoreError::invalid("due time must be HH:MM"))?)
            }
        };
        let mut p = Planner::new(&self.conn, self.ctx())?;
        deadline_conflicts(&mut p, date, time)
    }

    pub fn week_agenda(&self, week_of: NaiveDate) -> CoreResult<WeekAgenda> {
        use crate::engine::rows::{map_occurrence, OCC_SELECT};
        let env = self.env();
        let mut p = Planner::new(&self.conn, env.ctx)?;
        let schedule = week_from_planner(&mut p, week_of)?;
        let monday = schedule.week_monday;
        let sunday = monday + Duration::days(6);
        let midnight = |d: NaiveDate| fmt_utc(env.ctx.resolve_local(d.and_time(NaiveTime::MIN)));
        // The instant window is widened by two days on each side; the exact deadline date
        // (calendar or productivity, see `deadline_date`) is decided per occurrence.
        let lo = midnight(monday - Duration::days(2));
        let hi = midnight(sunday + Duration::days(3));
        let load = |sql: &str, args: &[&dyn rusqlite::ToSql]| -> CoreResult<Vec<Occurrence>> {
            let mut st = self.conn.prepare_cached(sql)?;
            let rows = st.query_map(args, |r| map_occurrence(r, env.now, env.today))?;
            Ok(rows.collect::<Result<_, _>>()?)
        };
        let mut deadlines: Vec<Occurrence> = load(
            &format!(
                "{OCC_SELECT} WHERE o.outcome = 'pending' AND t.archived_utc IS NULL
                   AND o.effective_deadline_utc >= ?1 AND o.effective_deadline_utc < ?2
                 ORDER BY o.effective_deadline_utc, t.display_order, o.id"
            ),
            &[&lo, &hi],
        )?
        .into_iter()
        .filter(|o| (monday..=sunday).contains(&deadline_date(&env.ctx, o)))
        .collect();
        let after = midnight(sunday);
        let mut later: Vec<Occurrence> = load(
            &format!(
                "{OCC_SELECT} WHERE o.outcome = 'pending' AND t.archived_utc IS NULL AND o.frequency = 'once'
                   AND o.effective_deadline_utc >= ?1
                 ORDER BY o.effective_deadline_utc, t.display_order, o.id LIMIT 200"
            ),
            &[&after],
        )?
        .into_iter()
        .filter(|o| deadline_date(&env.ctx, o) > sunday)
        .take(MAX_LATER)
        .collect();
        self.fill_conflicts(&mut p, &mut deadlines)?;
        self.fill_conflicts(&mut p, &mut later)?;
        Ok(WeekAgenda {
            schedule,
            deadlines,
            later,
        })
    }

    /// Fill `Occurrence::conflicts` for pending, not yet overdue occurrences. With a due time
    /// the deadline instant is checked; a one-off with a due date but no time gets `SameDay`
    /// conflicts for that date; other occurrences (deadline = end of a period) get none.
    pub(crate) fn fill_conflicts(
        &self,
        p: &mut Planner<'_>,
        occs: &mut [Occurrence],
    ) -> CoreResult<()> {
        let candidates: Vec<usize> = (0..occs.len())
            .filter(|&i| occs[i].outcome == Outcome::Pending && !occs[i].is_overdue)
            .collect();
        if candidates.is_empty() {
            return Ok(());
        }
        let date_only: Vec<String> = candidates
            .iter()
            .map(|&i| &occs[i])
            .filter(|o| !o.has_due_time && o.frequency == Frequency::Once)
            .map(|o| o.id.to_string())
            .collect();
        let mut with_due_date: HashSet<Id> = HashSet::new();
        if !date_only.is_empty() {
            // Integer ids only, so inlining them is safe.
            let mut st = self.conn.prepare(&format!(
                "SELECT o.id FROM occurrences o JOIN schedule_revisions r ON r.id = o.revision_id
                  WHERE r.due_date IS NOT NULL AND o.id IN ({})",
                date_only.join(",")
            ))?;
            let rows = st.query_map([], |r| r.get::<_, Id>(0))?;
            for id in rows {
                with_due_date.insert(id?);
            }
        }
        let ctx = p.ctx;
        for i in candidates {
            let o = &occs[i];
            let found = if o.has_due_time {
                let local = o
                    .effective_deadline_utc
                    .with_timezone(&ctx.tz)
                    .naive_local();
                let t = NaiveTime::from_hms_opt(local.hour(), local.minute(), 0)
                    .unwrap_or(NaiveTime::MIN);
                let date = local.date();
                let mut c = p.blocks_on(date - Duration::days(1))?;
                c.extend(p.blocks_on(date)?);
                conflicts_for(&c, date, Some((o.effective_deadline_utc, t)))
            } else if with_due_date.contains(&o.id) {
                let d = deadline_date(&ctx, o);
                conflicts_for(&p.blocks_during(d)?, d, None)
            } else {
                Vec::new()
            };
            occs[i].conflicts = found;
        }
        Ok(())
    }

    /// Commitments running on calendar date `d` (widget and day detail), including an
    /// overnight one carried over from the day before.
    pub(crate) fn commitments_on(&self, d: NaiveDate) -> CoreResult<Vec<ScheduleBlock>> {
        Planner::new(&self.conn, self.ctx())?.blocks_during(d)
    }
}

/// Date a deadline belongs to: the local calendar date for timed deadlines, the productivity
/// day containing it otherwise (a date-only deadline is the end of its due day).
pub(crate) fn deadline_date(ctx: &DayContext, o: &Occurrence) -> NaiveDate {
    if o.has_due_time {
        o.effective_deadline_utc
            .with_timezone(&ctx.tz)
            .naive_local()
            .date()
    } else {
        crate::engine::recurrence::deadline_day_of(ctx, o.effective_deadline_utc)
    }
}

fn week_from_planner(p: &mut Planner<'_>, week_of: NaiveDate) -> CoreResult<WeekSchedule> {
    let ctx = p.ctx;
    let w = p.week(week_of)?;
    let mut blocks: Vec<ScheduleBlock> = w.blocks.iter().map(|b| b.resolve(&ctx)).collect();
    sort_blocks(&mut blocks);
    Ok(WeekSchedule {
        week_monday: iso_monday(week_of),
        source: w.source,
        template_id: w.template_id,
        template_name: w.template_name.clone(),
        blocks,
    })
}

fn deadline_conflicts(
    p: &mut Planner<'_>,
    date: NaiveDate,
    time: Option<NaiveTime>,
) -> CoreResult<Vec<Conflict>> {
    match time {
        Some(t) => {
            let d = p.ctx.resolve_local(date.and_time(t));
            let mut c = p.blocks_on(date - Duration::days(1))?;
            c.extend(p.blocks_on(date)?);
            Ok(conflicts_for(&c, date, Some((d, t))))
        }
        None => Ok(conflicts_for(&p.blocks_during(date)?, date, None)),
    }
}
