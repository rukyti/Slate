//! Pure recurrence rules: which occurrences a schedule produces in a date range,
//! and their deadlines. No database access (unit-testable).
//!
//! Semantics are documented in `docs/RECURRENCE.md`. In short:
//! - every occurrence has a *period* (the productivity day, week or calendar month it belongs to),
//!   a *scheduled date* inside that period and an *original deadline*;
//! - it stays actionable at least until its period ends, and at least until the end of the
//!   productivity day that contains its deadline.
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Utc};

use crate::error::{CoreError, CoreResult};
use crate::models::{weekday_bit, Frequency, ScheduleSpec, Section};
use crate::time::{
    clamped_month_day, month_start, next_month_start, parse_hhmm, validate_hhmm, DayContext,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedOccurrence {
    pub scheduled_date: NaiveDate,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub original_deadline_utc: DateTime<Utc>,
    pub actionable_until_utc: DateTime<Utc>,
    pub deadline_day: NaiveDate,
    pub reminder_utc: Option<DateTime<Utc>>,
}

/// True when the spec produces at most one occurrence per period whose scheduled date is
/// not a specific calendar day (weekly without weekdays, monthly without a day, one-off).
pub fn is_whole_period(spec: &ScheduleSpec) -> bool {
    match spec.frequency {
        Frequency::Daily => false,
        Frequency::Weekly => spec.weekdays == 0,
        Frequency::Monthly => spec.month_day.is_none() && !spec.last_day_of_month,
        Frequency::Once => true,
    }
}

/// Deadline for a recurring occurrence: `due_time` on `day`, or the end of `day`.
pub(crate) fn deadline_on(
    ctx: &DayContext,
    day: NaiveDate,
    due: Option<NaiveTime>,
) -> DateTime<Utc> {
    match due {
        Some(t) => ctx.at_time(day, t),
        None => ctx.day_end(day),
    }
}

/// `max(start of period end, end of the productivity day containing the deadline)`.
pub fn actionable_until(
    ctx: &DayContext,
    period_end: NaiveDate,
    deadline: DateTime<Utc>,
) -> DateTime<Utc> {
    ctx.day_start(period_end)
        .max(ctx.day_end(deadline_day_of(ctx, deadline)))
}

/// Productivity day that contains a deadline (a deadline exactly at a day boundary belongs
/// to the day that ends there).
pub fn deadline_day_of(ctx: &DayContext, deadline: DateTime<Utc>) -> NaiveDate {
    ctx.date_of(deadline - Duration::seconds(1))
}

struct Builder<'a> {
    ctx: &'a DayContext,
    reminder: Option<NaiveTime>,
    out: Vec<PlannedOccurrence>,
}

impl Builder<'_> {
    fn push(
        &mut self,
        scheduled: NaiveDate,
        period: (NaiveDate, NaiveDate),
        deadline: DateTime<Utc>,
    ) {
        let ctx = self.ctx;
        self.out.push(PlannedOccurrence {
            scheduled_date: scheduled,
            period_start: period.0,
            period_end: period.1,
            original_deadline_utc: deadline,
            actionable_until_utc: actionable_until(ctx, period.1, deadline),
            deadline_day: deadline_day_of(ctx, deadline),
            reminder_utc: self.reminder.map(|t| ctx.at_time(scheduled, t)),
        });
    }
}

fn day_selected(weekdays: u8, d: NaiveDate) -> bool {
    weekdays == 0 || weekdays & weekday_bit(d.weekday()) != 0
}

/// Occurrences produced by `spec` whose scheduled date lies in [from, to_inclusive].
///
/// `spec.start_date` is a hard lower bound (None = no bound other than `from`, except for
/// one-off tasks which need a start date and otherwise produce nothing).
pub fn plan(
    spec: &ScheduleSpec,
    section: Section,
    ctx: &DayContext,
    from: NaiveDate,
    to_inclusive: NaiveDate,
) -> Vec<PlannedOccurrence> {
    let mut b = Builder {
        ctx,
        reminder: spec.reminder_time.as_deref().and_then(parse_hhmm),
        out: Vec::new(),
    };
    if from > to_inclusive {
        return b.out;
    }
    let due = spec.due_time.as_deref().and_then(parse_hhmm);
    let start = spec.start_date.unwrap_or(from);
    let lo = from.max(start);
    let to = to_inclusive;
    if lo > to {
        return b.out;
    }
    let in_range = |d: NaiveDate| d >= lo && d <= to;

    match spec.frequency {
        Frequency::Daily => {
            let mut d = lo;
            while d <= to {
                if day_selected(spec.weekdays, d) {
                    b.push(d, (d, d + Duration::days(1)), deadline_on(ctx, d, due));
                }
                d += Duration::days(1);
            }
        }
        Frequency::Weekly => {
            let mut ws = ctx.week_start_of(lo);
            while ws <= to {
                let we = ws + Duration::days(7);
                if spec.weekdays == 0 {
                    let s = ws.max(start);
                    if in_range(s) && s < we {
                        b.push(s, (ws, we), deadline_on(ctx, we - Duration::days(1), due));
                    }
                } else {
                    for i in 0..7 {
                        let d = ws + Duration::days(i);
                        if in_range(d) && day_selected(spec.weekdays, d) {
                            b.push(d, (ws, we), deadline_on(ctx, d, due));
                        }
                    }
                }
                ws = we;
            }
        }
        Frequency::Monthly => {
            let mut ms = month_start(lo);
            while ms <= to {
                let me = next_month_start(ms);
                let target = if spec.last_day_of_month {
                    Some(me - Duration::days(1))
                } else {
                    spec.month_day.map(|md| clamped_month_day(ms, md))
                };
                match target {
                    Some(d) => {
                        if in_range(d) {
                            b.push(d, (ms, me), deadline_on(ctx, d, due));
                        }
                    }
                    None => {
                        let s = ms.max(start);
                        if in_range(s) {
                            b.push(s, (ms, me), deadline_on(ctx, me - Duration::days(1), due));
                        }
                    }
                }
                ms = me;
            }
        }
        Frequency::Once => {
            let Some(s) = spec.start_date else {
                return b.out;
            };
            if in_range(s) {
                let period = ctx.period_of(section, s);
                let deadline = match (spec.due_date, due) {
                    (Some(dd), t) => deadline_on(ctx, dd, t),
                    (None, Some(t)) => ctx.at_time(s, t),
                    (None, None) => ctx.day_start(period.1),
                };
                b.push(s, period, deadline);
            }
        }
    }
    b.out
}

/// Structural validation of a schedule for a section. Does not apply defaults.
pub fn validate_spec(spec: &ScheduleSpec, section: Section) -> CoreResult<()> {
    let bad = |m: &str| Err(CoreError::invalid(m));
    match spec.frequency {
        Frequency::Once => {
            if spec.recurring {
                return bad("one-off tasks cannot recur");
            }
        }
        f => {
            if !spec.recurring {
                return bad("non-recurring tasks must use the one-off frequency");
            }
            if f.as_str() != section.as_str() {
                return bad("a recurring task's section must match its frequency");
            }
        }
    }
    if spec.weekdays > 127 {
        return bad("weekdays must be a 7-bit mask");
    }
    if spec.weekdays != 0 && !matches!(spec.frequency, Frequency::Daily | Frequency::Weekly) {
        return bad("weekdays only apply to daily and weekly tasks");
    }
    if let Some(md) = spec.month_day {
        if spec.frequency != Frequency::Monthly {
            return bad("day of month only applies to monthly tasks");
        }
        if !(1..=31).contains(&md) {
            return bad("day of month must be 1-31");
        }
    }
    if spec.last_day_of_month && spec.frequency != Frequency::Monthly {
        return bad("last day of month only applies to monthly tasks");
    }
    if let Some(dd) = spec.due_date {
        if spec.frequency != Frequency::Once {
            return bad("a due date only applies to one-off tasks");
        }
        if let Some(s) = spec.start_date {
            if dd < s {
                return bad("due date must not be before the start date");
            }
        }
    }
    if let Some(t) = &spec.due_time {
        validate_hhmm(t, "due time")?;
    }
    if let Some(t) = &spec.reminder_time {
        validate_hhmm(t, "reminder time")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Weekday};
    use chrono_tz::{America::New_York, Europe::London, Tz};

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }
    fn utc(y: i32, m: u32, day: u32, h: u32, mi: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, day, h, mi, 0).unwrap()
    }
    fn ctx(tz: Tz, reset_h: u32, ws: Weekday) -> DayContext {
        DayContext::new(tz, reset_h * 60, ws)
    }
    fn spec(f: Frequency) -> ScheduleSpec {
        ScheduleSpec {
            frequency: f,
            recurring: f != Frequency::Once,
            weekdays: 0,
            month_day: None,
            last_day_of_month: false,
            start_date: None,
            due_date: None,
            due_time: None,
            reminder_time: None,
        }
    }
    fn dates(v: &[PlannedOccurrence]) -> Vec<NaiveDate> {
        v.iter().map(|p| p.scheduled_date).collect()
    }
    const MON: u8 = 1;
    const WED: u8 = 4;
    const SAT: u8 = 32;
    const SUN: u8 = 64;

    #[test]
    fn daily_every_day_with_end_of_day_deadline() {
        let c = ctx(London, 0, Weekday::Mon);
        let p = plan(
            &spec(Frequency::Daily),
            Section::Daily,
            &c,
            d(2026, 12, 10),
            d(2026, 12, 12),
        );
        assert_eq!(
            dates(&p),
            vec![d(2026, 12, 10), d(2026, 12, 11), d(2026, 12, 12)]
        );
        assert_eq!(p[0].period_start, d(2026, 12, 10));
        assert_eq!(p[0].period_end, d(2026, 12, 11));
        assert_eq!(p[0].original_deadline_utc, utc(2026, 12, 11, 0, 0));
        assert_eq!(p[0].actionable_until_utc, utc(2026, 12, 11, 0, 0));
        assert_eq!(p[0].deadline_day, d(2026, 12, 10));
        assert_eq!(p[0].reminder_utc, None);
    }

    #[test]
    fn daily_respects_start_date_and_weekdays() {
        let c = ctx(London, 0, Weekday::Mon);
        let mut s = spec(Frequency::Daily);
        s.weekdays = MON | WED | SAT;
        s.start_date = Some(d(2026, 12, 8)); // Tuesday
        let p = plan(&s, Section::Daily, &c, d(2026, 12, 1), d(2026, 12, 14));
        assert_eq!(
            dates(&p),
            vec![d(2026, 12, 9), d(2026, 12, 12), d(2026, 12, 14)]
        );
    }

    #[test]
    fn weekly_whole_week_monday_and_sunday_start() {
        let mut s = spec(Frequency::Weekly);
        s.start_date = Some(d(2026, 12, 9)); // Wednesday
        let c = ctx(London, 0, Weekday::Mon);
        let p = plan(&s, Section::Weekly, &c, d(2026, 12, 1), d(2026, 12, 20));
        assert_eq!(dates(&p), vec![d(2026, 12, 9), d(2026, 12, 14)]);
        assert_eq!(
            (p[0].period_start, p[0].period_end),
            (d(2026, 12, 7), d(2026, 12, 14))
        );
        assert_eq!(p[0].original_deadline_utc, utc(2026, 12, 14, 0, 0));
        assert_eq!(p[0].deadline_day, d(2026, 12, 13));

        let c = ctx(London, 0, Weekday::Sun);
        let p = plan(&s, Section::Weekly, &c, d(2026, 12, 1), d(2026, 12, 20));
        assert_eq!(
            dates(&p),
            vec![d(2026, 12, 9), d(2026, 12, 13), d(2026, 12, 20)]
        );
        assert_eq!(
            (p[1].period_start, p[1].period_end),
            (d(2026, 12, 13), d(2026, 12, 20))
        );
        assert_eq!(p[1].original_deadline_utc, utc(2026, 12, 20, 0, 0));
    }

    #[test]
    fn weekly_selected_weekdays_are_actionable_until_week_end() {
        let mut s = spec(Frequency::Weekly);
        s.weekdays = MON | WED | SAT;
        s.start_date = Some(d(2026, 12, 7));
        let c = ctx(London, 0, Weekday::Mon);
        let p = plan(&s, Section::Weekly, &c, d(2026, 12, 7), d(2026, 12, 13));
        assert_eq!(
            dates(&p),
            vec![d(2026, 12, 7), d(2026, 12, 9), d(2026, 12, 12)]
        );
        for o in &p {
            assert_eq!(
                (o.period_start, o.period_end),
                (d(2026, 12, 7), d(2026, 12, 14))
            );
            assert_eq!(o.actionable_until_utc, utc(2026, 12, 14, 0, 0));
        }
        assert_eq!(p[0].original_deadline_utc, utc(2026, 12, 8, 0, 0));
        assert_eq!(p[0].deadline_day, d(2026, 12, 7));

        // Sunday-start week: Sunday belongs to the beginning of the week.
        s.weekdays = SUN | SAT;
        let c = ctx(London, 0, Weekday::Sun);
        let p = plan(&s, Section::Weekly, &c, d(2026, 12, 13), d(2026, 12, 19));
        assert_eq!(dates(&p), vec![d(2026, 12, 13), d(2026, 12, 19)]);
        assert_eq!(p[0].period_start, d(2026, 12, 13));
    }

    #[test]
    fn monthly_day_31_clamps_including_leap_years() {
        let mut s = spec(Frequency::Monthly);
        s.month_day = Some(31);
        s.start_date = Some(d(2027, 1, 1));
        let c = ctx(London, 0, Weekday::Mon);
        let p = plan(&s, Section::Monthly, &c, d(2027, 1, 1), d(2027, 4, 30));
        assert_eq!(
            dates(&p),
            vec![
                d(2027, 1, 31),
                d(2027, 2, 28),
                d(2027, 3, 31),
                d(2027, 4, 30)
            ]
        );
        assert_eq!(
            (p[1].period_start, p[1].period_end),
            (d(2027, 2, 1), d(2027, 3, 1))
        );
        assert_eq!(p[1].original_deadline_utc, utc(2027, 3, 1, 0, 0));

        s.start_date = Some(d(2028, 2, 1));
        let p = plan(&s, Section::Monthly, &c, d(2028, 2, 1), d(2028, 2, 29));
        assert_eq!(dates(&p), vec![d(2028, 2, 29)]);

        s.month_day = Some(30);
        s.start_date = Some(d(2027, 2, 1));
        let p = plan(&s, Section::Monthly, &c, d(2027, 2, 1), d(2027, 4, 30));
        assert_eq!(
            dates(&p),
            vec![d(2027, 2, 28), d(2027, 3, 30), d(2027, 4, 30)]
        );
    }

    #[test]
    fn monthly_last_day_and_whole_month() {
        let c = ctx(London, 0, Weekday::Mon);
        let mut s = spec(Frequency::Monthly);
        s.last_day_of_month = true;
        s.month_day = Some(5); // overridden
        s.start_date = Some(d(2028, 1, 15));
        let p = plan(&s, Section::Monthly, &c, d(2028, 1, 1), d(2028, 4, 30));
        assert_eq!(
            dates(&p),
            vec![
                d(2028, 1, 31),
                d(2028, 2, 29),
                d(2028, 3, 31),
                d(2028, 4, 30)
            ]
        );

        let mut s = spec(Frequency::Monthly);
        s.start_date = Some(d(2026, 12, 12));
        let p = plan(&s, Section::Monthly, &c, d(2026, 12, 1), d(2027, 1, 31));
        assert_eq!(dates(&p), vec![d(2026, 12, 12), d(2027, 1, 1)]);
        assert_eq!(p[0].original_deadline_utc, utc(2027, 1, 1, 0, 0));
        assert_eq!(p[0].deadline_day, d(2026, 12, 31));
    }

    #[test]
    fn monthly_day_before_start_waits_for_next_month() {
        let c = ctx(London, 0, Weekday::Mon);
        let mut s = spec(Frequency::Monthly);
        s.month_day = Some(5);
        s.start_date = Some(d(2026, 12, 10));
        let p = plan(&s, Section::Monthly, &c, d(2026, 12, 1), d(2027, 2, 28));
        assert_eq!(dates(&p), vec![d(2027, 1, 5), d(2027, 2, 5)]);
        // available from the start of its month
        assert_eq!(p[0].period_start, d(2027, 1, 1));
    }

    #[test]
    fn once_uses_section_period_and_due_date() {
        let c = ctx(London, 0, Weekday::Mon);
        let mut s = spec(Frequency::Once);
        s.start_date = Some(d(2026, 12, 9));
        let p = plan(&s, Section::Weekly, &c, d(2026, 12, 1), d(2026, 12, 31));
        assert_eq!(p.len(), 1);
        assert_eq!(
            (p[0].period_start, p[0].period_end),
            (d(2026, 12, 7), d(2026, 12, 14))
        );
        assert_eq!(p[0].original_deadline_utc, utc(2026, 12, 14, 0, 0));

        s.due_date = Some(d(2026, 12, 20));
        let p = plan(&s, Section::Daily, &c, d(2026, 12, 1), d(2026, 12, 31));
        assert_eq!(
            (p[0].period_start, p[0].period_end),
            (d(2026, 12, 9), d(2026, 12, 10))
        );
        assert_eq!(p[0].original_deadline_utc, utc(2026, 12, 21, 0, 0));
        assert_eq!(p[0].actionable_until_utc, utc(2026, 12, 21, 0, 0));
        assert_eq!(p[0].deadline_day, d(2026, 12, 20));

        s.due_time = Some("17:30".into());
        let p = plan(&s, Section::Daily, &c, d(2026, 12, 1), d(2026, 12, 31));
        assert_eq!(p[0].original_deadline_utc, utc(2026, 12, 20, 17, 30));

        // out of range
        assert!(plan(&s, Section::Daily, &c, d(2026, 12, 10), d(2026, 12, 31)).is_empty());
        // no start date: nothing
        s.start_date = None;
        assert!(plan(&s, Section::Daily, &c, d(2026, 12, 1), d(2026, 12, 31)).is_empty());
    }

    #[test]
    fn due_time_and_reminder() {
        let c = ctx(London, 0, Weekday::Mon);
        let mut s = spec(Frequency::Daily);
        s.due_time = Some("18:00".into());
        s.reminder_time = Some("09:15".into());
        let p = plan(&s, Section::Daily, &c, d(2026, 12, 12), d(2026, 12, 12));
        assert_eq!(p[0].original_deadline_utc, utc(2026, 12, 12, 18, 0));
        assert_eq!(p[0].actionable_until_utc, utc(2026, 12, 13, 0, 0));
        assert_eq!(p[0].reminder_utc, Some(utc(2026, 12, 12, 9, 15)));

        // Weekly whole-week: due time applies to the last day of the week.
        let mut s = spec(Frequency::Weekly);
        s.due_time = Some("18:00".into());
        s.start_date = Some(d(2026, 12, 7));
        let p = plan(&s, Section::Weekly, &c, d(2026, 12, 7), d(2026, 12, 13));
        assert_eq!(p[0].original_deadline_utc, utc(2026, 12, 13, 18, 0));
    }

    #[test]
    fn reset_time_shifts_boundaries() {
        // Reset 07:00: day 12 runs 12th 07:00 .. 13th 07:00 local.
        let c = ctx(London, 7, Weekday::Mon);
        let p = plan(
            &spec(Frequency::Daily),
            Section::Daily,
            &c,
            d(2026, 12, 12),
            d(2026, 12, 12),
        );
        assert_eq!(p[0].original_deadline_utc, utc(2026, 12, 13, 7, 0));
        // A completion at 03:00 on the 13th still counts for the 12th.
        assert_eq!(c.date_of(utc(2026, 12, 13, 3, 0)), d(2026, 12, 12));
        assert!(utc(2026, 12, 13, 3, 0) < p[0].original_deadline_utc);

        let c = ctx(London, 4, Weekday::Mon);
        let p = plan(
            &spec(Frequency::Daily),
            Section::Daily,
            &c,
            d(2026, 12, 12),
            d(2026, 12, 12),
        );
        assert_eq!(p[0].original_deadline_utc, utc(2026, 12, 13, 4, 0));
    }

    #[test]
    fn due_time_before_reset_time_is_the_following_night() {
        let c = ctx(London, 4, Weekday::Mon);
        let mut s = spec(Frequency::Daily);
        s.due_time = Some("02:00".into());
        let p = plan(&s, Section::Daily, &c, d(2026, 12, 12), d(2026, 12, 12));
        assert_eq!(p[0].original_deadline_utc, utc(2026, 12, 13, 2, 0));
        assert_eq!(p[0].deadline_day, d(2026, 12, 12));
        assert_eq!(p[0].actionable_until_utc, utc(2026, 12, 13, 4, 0));
    }

    #[test]
    fn dst_spring_forward_london_and_new_york() {
        let c = ctx(London, 0, Weekday::Mon);
        let p = plan(
            &spec(Frequency::Daily),
            Section::Daily,
            &c,
            d(2026, 3, 28),
            d(2026, 3, 30),
        );
        // 28th ends at 00:00 GMT; 29th (23h long) ends at 00:00 BST = 23:00 UTC.
        assert_eq!(p[0].original_deadline_utc, utc(2026, 3, 29, 0, 0));
        assert_eq!(p[1].original_deadline_utc, utc(2026, 3, 29, 23, 0));
        assert_eq!(
            p[1].original_deadline_utc - c.day_start(d(2026, 3, 29)),
            Duration::hours(23)
        );

        // New York: 8 Mar 2026 02:00 -> 03:00. Due 02:30 does not exist -> resolves after the gap.
        let c = ctx(New_York, 0, Weekday::Mon);
        let mut s = spec(Frequency::Daily);
        s.due_time = Some("02:30".into());
        let p = plan(&s, Section::Daily, &c, d(2026, 3, 8), d(2026, 3, 8));
        assert_eq!(p[0].original_deadline_utc, utc(2026, 3, 8, 7, 0)); // 03:00 EDT
        assert_eq!(p[0].deadline_day, d(2026, 3, 8));
        assert_eq!(p[0].actionable_until_utc, utc(2026, 3, 9, 4, 0)); // midnight EDT
    }

    #[test]
    fn dst_fall_back_london_and_new_york() {
        let c = ctx(London, 0, Weekday::Mon);
        let p = plan(
            &spec(Frequency::Daily),
            Section::Daily,
            &c,
            d(2026, 10, 25),
            d(2026, 10, 25),
        );
        assert_eq!(
            p[0].original_deadline_utc - c.day_start(d(2026, 10, 25)),
            Duration::hours(25)
        );

        // New York 1 Nov 2026: 01:30 happens twice; earliest (EDT) is used.
        let c = ctx(New_York, 0, Weekday::Mon);
        let mut s = spec(Frequency::Daily);
        s.due_time = Some("01:30".into());
        let p = plan(&s, Section::Daily, &c, d(2026, 11, 1), d(2026, 11, 1));
        assert_eq!(p[0].original_deadline_utc, utc(2026, 11, 1, 5, 30));
        // Reset 01:30 on fall-back day: the day still starts once and is 25h long.
        let c = DayContext::new(New_York, 90, Weekday::Mon);
        let p = plan(
            &spec(Frequency::Daily),
            Section::Daily,
            &c,
            d(2026, 10, 31),
            d(2026, 11, 1),
        );
        assert_eq!(p[0].original_deadline_utc, utc(2026, 11, 1, 5, 30));
        assert_eq!(p[1].original_deadline_utc, utc(2026, 11, 2, 6, 30));
    }

    #[test]
    fn empty_and_inverted_ranges() {
        let c = ctx(London, 0, Weekday::Mon);
        assert!(plan(
            &spec(Frequency::Daily),
            Section::Daily,
            &c,
            d(2026, 12, 12),
            d(2026, 12, 11)
        )
        .is_empty());
        let mut s = spec(Frequency::Daily);
        s.start_date = Some(d(2027, 1, 1));
        assert!(plan(&s, Section::Daily, &c, d(2026, 12, 1), d(2026, 12, 31)).is_empty());
    }

    #[test]
    fn validation_rules() {
        let ok = |s: &ScheduleSpec, sec| validate_spec(s, sec).is_ok();
        assert!(ok(&spec(Frequency::Daily), Section::Daily));
        assert!(!ok(&spec(Frequency::Daily), Section::Weekly));
        let mut once = spec(Frequency::Once);
        assert!(ok(&once, Section::Weekly));
        once.recurring = true;
        assert!(!ok(&once, Section::Daily));
        let mut s = spec(Frequency::Daily);
        s.recurring = false;
        assert!(!ok(&s, Section::Daily));
        let mut s = spec(Frequency::Monthly);
        s.weekdays = 1;
        assert!(!ok(&s, Section::Monthly));
        let mut s = spec(Frequency::Weekly);
        s.weekdays = 128;
        assert!(!ok(&s, Section::Weekly));
        let mut s = spec(Frequency::Monthly);
        s.month_day = Some(0);
        assert!(!ok(&s, Section::Monthly));
        s.month_day = Some(31);
        assert!(ok(&s, Section::Monthly));
        let mut s = spec(Frequency::Daily);
        s.month_day = Some(3);
        assert!(!ok(&s, Section::Daily));
        let mut s = spec(Frequency::Weekly);
        s.last_day_of_month = true;
        assert!(!ok(&s, Section::Weekly));
        let mut s = spec(Frequency::Daily);
        s.due_date = Some(d(2026, 12, 12));
        assert!(!ok(&s, Section::Daily));
        let mut s = spec(Frequency::Once);
        s.start_date = Some(d(2026, 12, 12));
        s.due_date = Some(d(2026, 12, 11));
        assert!(!ok(&s, Section::Daily));
        s.due_date = Some(d(2026, 12, 12));
        assert!(ok(&s, Section::Daily));
        s.due_time = Some("24:00".into());
        assert!(!ok(&s, Section::Daily));
        s.due_time = Some("23:59".into());
        s.reminder_time = Some("9am".into());
        assert!(!ok(&s, Section::Daily));
    }
}
