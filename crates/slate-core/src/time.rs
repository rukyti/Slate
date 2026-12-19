//! Productivity-day arithmetic. Day D runs from `D + reset_time` to `(D+1) + reset_time`.
//! DST: ambiguous local times take the earliest instant, skipped ones the first valid instant.
use chrono::{
    DateTime, Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc,
    Weekday,
};
use chrono_tz::Tz;

use crate::error::{CoreError, CoreResult};
use crate::models::{Section, Settings};

/// Calendar context used by every scheduling computation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayContext {
    pub tz: Tz,
    /// Minutes after local midnight at which a productivity day starts (0..1440).
    pub reset_minutes: u32,
    pub week_start: Weekday,
}

impl DayContext {
    pub fn new(tz: Tz, reset_minutes: u32, week_start: Weekday) -> Self {
        Self {
            tz,
            reset_minutes: reset_minutes % 1440,
            week_start,
        }
    }

    /// Build from settings and the current system zone.
    pub fn from_settings(s: &Settings) -> Self {
        let reset = parse_hhmm(&s.general.daily_reset_time)
            .map(minutes_of)
            .unwrap_or(0);
        let week_start = weekday_from_index(s.general.week_start);
        Self::new(system_tz(), reset, week_start)
    }

    /// Productivity date that contains `instant`.
    pub fn date_of(&self, instant: DateTime<Utc>) -> NaiveDate {
        let local = instant.with_timezone(&self.tz).naive_local();
        let d = (local - Duration::minutes(self.reset_minutes as i64)).date();
        // Agree with day_start when the reset time falls in a DST fold or gap.
        if instant < self.day_start(d) {
            d - Duration::days(1)
        } else if instant >= self.day_end(d) {
            d + Duration::days(1)
        } else {
            d
        }
    }

    /// UTC instant at which productivity date `d` begins.
    pub fn day_start(&self, d: NaiveDate) -> DateTime<Utc> {
        let naive = d.and_time(NaiveTime::MIN) + Duration::minutes(self.reset_minutes as i64);
        self.resolve_local(naive)
    }

    /// UTC instant at which productivity date `d` ends (= start of the next day).
    pub fn day_end(&self, d: NaiveDate) -> DateTime<Utc> {
        self.day_start(d + Duration::days(1))
    }

    /// Instant for a wall-clock time on a productivity day. Times earlier than the reset
    /// time belong to the *following* calendar date (e.g. reset 04:00, due 02:00 => the night after).
    pub fn at_time(&self, d: NaiveDate, t: NaiveTime) -> DateTime<Utc> {
        let cal_date = if minutes_of(t) < self.reset_minutes {
            d + Duration::days(1)
        } else {
            d
        };
        self.resolve_local(cal_date.and_time(t))
    }

    /// Resolve a local wall-clock time in this zone, handling DST gaps and folds.
    pub fn resolve_local(&self, naive: NaiveDateTime) -> DateTime<Utc> {
        match self.tz.from_local_datetime(&naive) {
            LocalResult::Single(t) => t.with_timezone(&Utc),
            LocalResult::Ambiguous(a, b) => a.min(b).with_timezone(&Utc),
            LocalResult::None => {
                // Inside a DST gap: step forward until the wall-clock time exists (gaps are <= 2h in practice).
                let mut probe = naive;
                for _ in 0..(4 * 24) {
                    probe += Duration::minutes(15);
                    if let Some(t) = self.tz.from_local_datetime(&probe).earliest() {
                        return t.with_timezone(&Utc);
                    }
                }
                Utc.from_utc_datetime(&naive)
            }
        }
    }

    pub fn week_start_of(&self, d: NaiveDate) -> NaiveDate {
        let offset = (7 + d.weekday().num_days_from_monday() as i64
            - self.week_start.num_days_from_monday() as i64)
            % 7;
        d - Duration::days(offset)
    }

    /// Period [start, end) of the given section kind containing productivity date `d`.
    pub fn period_of(&self, section: Section, d: NaiveDate) -> (NaiveDate, NaiveDate) {
        match section {
            Section::Daily => (d, d + Duration::days(1)),
            Section::Weekly => {
                let s = self.week_start_of(d);
                (s, s + Duration::days(7))
            }
            Section::Monthly => {
                let s = month_start(d);
                (s, next_month_start(d))
            }
        }
    }
}

pub fn month_start(d: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(d.year(), d.month(), 1).expect("valid month start")
}

pub fn next_month_start(d: NaiveDate) -> NaiveDate {
    if d.month() == 12 {
        NaiveDate::from_ymd_opt(d.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(d.year(), d.month() + 1, 1)
    }
    .expect("valid next month")
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    let first = NaiveDate::from_ymd_opt(year, month, 1).expect("valid month");
    (next_month_start(first) - first).num_days() as u32
}

/// Day `day` of the month containing `d`, clamped to the last valid day (31 -> 30/29/28).
pub fn clamped_month_day(d: NaiveDate, day: u8) -> NaiveDate {
    let last = days_in_month(d.year(), d.month());
    NaiveDate::from_ymd_opt(d.year(), d.month(), (day as u32).clamp(1, last))
        .expect("clamped day valid")
}

pub fn last_day_of_month(d: NaiveDate) -> NaiveDate {
    next_month_start(d) - Duration::days(1)
}

pub fn weekday_from_index(i: u8) -> Weekday {
    match i % 7 {
        0 => Weekday::Mon,
        1 => Weekday::Tue,
        2 => Weekday::Wed,
        3 => Weekday::Thu,
        4 => Weekday::Fri,
        5 => Weekday::Sat,
        _ => Weekday::Sun,
    }
}

pub fn parse_hhmm(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M").ok()
}

pub fn validate_hhmm(s: &str, field: &str) -> CoreResult<NaiveTime> {
    parse_hhmm(s).ok_or_else(|| CoreError::invalid(format!("{field} must be HH:MM")))
}

pub fn minutes_of(t: NaiveTime) -> u32 {
    use chrono::Timelike;
    t.hour() * 60 + t.minute()
}

/// Current system IANA zone; falls back to UTC if it cannot be determined.
pub fn system_tz() -> Tz {
    iana_time_zone::get_timezone()
        .ok()
        .and_then(|n| n.parse::<Tz>().ok())
        .unwrap_or(Tz::UTC)
}

pub fn fmt_date(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}
pub fn parse_date(s: &str) -> CoreResult<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .ok()
        .filter(|d| (1970..=9999).contains(&d.year()))
        .ok_or_else(|| CoreError::Format(format!("bad date {s:?}")))
}
pub fn fmt_utc(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}
pub fn parse_utc(s: &str) -> CoreResult<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .map(|t| t.with_timezone(&Utc))
        .map_err(|_| CoreError::Format(format!("bad timestamp {s:?}")))
}

/// Source of "now"; injectable for tests.
pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}
pub struct SystemClock;
impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// Fixed/settable clock for tests.
pub struct FixedClock(pub std::sync::Mutex<DateTime<Utc>>);
impl FixedClock {
    pub fn new(t: DateTime<Utc>) -> Self {
        Self(std::sync::Mutex::new(t))
    }
    pub fn set(&self, t: DateTime<Utc>) {
        *self.0.lock().unwrap() = t;
    }
    pub fn advance(&self, d: Duration) {
        let mut g = self.0.lock().unwrap();
        *g += d;
    }
}
impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::Europe::London;

    fn ctx(reset: u32) -> DayContext {
        DayContext::new(London, reset, Weekday::Mon)
    }

    #[test]
    fn reset_time_shifts_day() {
        let c = ctx(7 * 60);
        // 03:00 local on 13 Dec (GMT) belongs to the 12th.
        let t = Utc.with_ymd_and_hms(2026, 12, 13, 3, 0, 0).unwrap();
        assert_eq!(c.date_of(t), NaiveDate::from_ymd_opt(2026, 12, 12).unwrap());
        let t = Utc.with_ymd_and_hms(2026, 12, 13, 7, 0, 0).unwrap();
        assert_eq!(c.date_of(t), NaiveDate::from_ymd_opt(2026, 12, 13).unwrap());
    }

    #[test]
    fn dst_spring_forward_gap_resolves_after_gap() {
        // 29 Mar 2026: 01:00 -> 02:00 BST. Reset 01:30 does not exist that day.
        let c = ctx(90);
        let start = c.day_start(NaiveDate::from_ymd_opt(2026, 3, 29).unwrap());
        assert_eq!(start, Utc.with_ymd_and_hms(2026, 3, 29, 1, 0, 0).unwrap()); // 02:00 BST
    }

    #[test]
    fn dst_fall_back_ambiguous_takes_earliest() {
        // 25 Oct 2026: 02:00 BST -> 01:00 GMT. 01:30 happens twice.
        let c = ctx(90);
        let start = c.day_start(NaiveDate::from_ymd_opt(2026, 10, 25).unwrap());
        assert_eq!(start, Utc.with_ymd_and_hms(2026, 10, 25, 0, 30, 0).unwrap());
    }

    #[test]
    fn date_of_matches_day_start_in_fold() {
        let c = ctx(90);
        let d = NaiveDate::from_ymd_opt(2026, 10, 25).unwrap();
        // 01:00 GMT is the second 01:00 local, after the day started at the first 01:30.
        assert_eq!(
            c.date_of(Utc.with_ymd_and_hms(2026, 10, 25, 1, 0, 0).unwrap()),
            d
        );
        assert_eq!(c.date_of(c.day_start(d)), d);
        assert_eq!(
            c.date_of(c.day_start(d) - Duration::seconds(1)),
            d - Duration::days(1)
        );
    }

    #[test]
    fn parse_date_rejects_far_years() {
        assert!(parse_date("2026-12-12").is_ok());
        assert!(parse_date("0001-01-01").is_err());
        assert!(parse_date("+262000-01-01").is_err());
    }

    #[test]
    fn day_lengths_across_dst() {
        let c = ctx(0);
        let d = NaiveDate::from_ymd_opt(2026, 3, 29).unwrap();
        assert_eq!((c.day_end(d) - c.day_start(d)).num_hours(), 23);
        let d = NaiveDate::from_ymd_opt(2026, 10, 25).unwrap();
        assert_eq!((c.day_end(d) - c.day_start(d)).num_hours(), 25);
    }

    #[test]
    fn week_and_month_periods() {
        let c = DayContext::new(London, 0, Weekday::Sun);
        let sat = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
        assert_eq!(
            c.week_start_of(sat),
            NaiveDate::from_ymd_opt(2026, 12, 6).unwrap()
        );
        assert_eq!(
            clamped_month_day(NaiveDate::from_ymd_opt(2028, 2, 3).unwrap(), 31),
            NaiveDate::from_ymd_opt(2028, 2, 29).unwrap()
        );
        assert_eq!(
            clamped_month_day(NaiveDate::from_ymd_opt(2027, 2, 3).unwrap(), 30),
            NaiveDate::from_ymd_opt(2027, 2, 28).unwrap()
        );
        assert_eq!(
            last_day_of_month(NaiveDate::from_ymd_opt(2026, 4, 9).unwrap()),
            NaiveDate::from_ymd_opt(2026, 4, 30).unwrap()
        );
    }

    #[test]
    fn due_time_before_reset_is_next_calendar_day() {
        let c = ctx(4 * 60);
        let d = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
        let t = c.at_time(d, NaiveTime::from_hms_opt(2, 0, 0).unwrap());
        assert_eq!(t, Utc.with_ymd_and_hms(2026, 12, 13, 2, 0, 0).unwrap());
    }
}
