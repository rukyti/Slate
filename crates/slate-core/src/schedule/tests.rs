//! Schedule tests: fixed clock, Europe/London (== UTC in December, so expectations stay readable).
//! 12 Dec 2026 is a Saturday; 18 Dec 2026 a Friday; 1 Jan 2027 a Friday.
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use chrono_tz::Europe::London;

use crate::db::Store;
use crate::models::*;
use crate::time::FixedClock;

fn at(y: i32, m: u32, d: u32, h: u32, mi: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, m, d, h, mi, 0).unwrap()
}
fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}
fn setup(now: DateTime<Utc>) -> (Store, Arc<FixedClock>) {
    let clock = Arc::new(FixedClock::new(now));
    let mut s = Store::open_in_memory(clock.clone()).unwrap();
    s.set_timezone_override(Some(London));
    (s, clock)
}
fn b(weekday: u8, start: &str, end: &str, label: &str) -> BlockInput {
    BlockInput {
        weekday,
        start: start.into(),
        end: end.into(),
        label: label.into(),
        color: Default::default(),
    }
}
/// Example: work Friday, Saturday and Sunday.
fn work_weekends() -> Vec<BlockInput> {
    vec![
        b(4, "07:00", "15:00", "Work"),
        b(5, "07:00", "15:00", "Work"),
        b(6, "07:00", "15:00", "Work"),
    ]
}
fn once(section: Section, due_date: Option<NaiveDate>, due_time: Option<&str>) -> NewTask {
    NewTask {
        title: "Secret title".into(),
        notes: String::new(),
        section,
        priority: Priority::Normal,
        category_id: None,
        schedule: ScheduleSpec {
            frequency: Frequency::Once,
            recurring: false,
            weekdays: 0,
            month_day: None,
            last_day_of_month: false,
            start_date: None,
            due_date,
            due_time: due_time.map(Into::into),
            reminder_time: None,
        },
    }
}
fn kinds(c: &[Conflict]) -> Vec<ConflictKind> {
    c.iter().map(|c| c.kind).collect()
}
fn find(v: &WidgetView, task: Id) -> &Occurrence {
    v.sections
        .iter()
        .flat_map(|s| s.items.iter().chain(s.overdue.iter()))
        .find(|o| o.task_id == task)
        .expect("occurrence in widget")
}

// ---------------------------------------------------------------- templates

#[test]
fn template_validation_and_normalisation() {
    let (mut s, _) = setup(at(2026, 12, 12, 10, 0));
    let bad = |s: &mut Store, name: &str, blocks: Vec<BlockInput>| {
        s.save_template(None, name.into(), blocks, false)
            .unwrap_err()
            .code()
    };
    assert_eq!(bad(&mut s, "   ", vec![]), "invalid");
    assert_eq!(bad(&mut s, &"x".repeat(61), vec![]), "invalid");
    assert_eq!(
        bad(&mut s, "A", vec![b(7, "07:00", "08:00", "x")]),
        "invalid"
    );
    assert_eq!(
        bad(&mut s, "A", vec![b(0, "7:00", "08:00", "x")]),
        "invalid"
    );
    assert_eq!(
        bad(&mut s, "A", vec![b(0, "07:00", "24:00", "x")]),
        "invalid"
    );
    assert_eq!(
        bad(&mut s, "A", vec![b(0, "07:00", "07:00", "x")]),
        "invalid"
    );
    assert_eq!(
        bad(&mut s, "A", vec![b(0, "07:00", "08:00", "  ")]),
        "invalid"
    );
    assert_eq!(
        bad(&mut s, "A", vec![b(0, "07:00", "08:00", &"y".repeat(81))]),
        "invalid"
    );
    assert_eq!(
        bad(&mut s, "A", vec![b(0, "07:00", "08:00", "x"); 101]),
        "invalid"
    );
    assert!(
        s.list_templates().unwrap().is_empty(),
        "nothing was written"
    );

    let t = s
        .save_template(
            None,
            "  Work weeks ".into(),
            vec![
                b(6, "07:00", "15:00", " Work "),
                b(4, " 07:00", "15:00 ", "Work"),
            ],
            false,
        )
        .unwrap();
    assert_eq!(t.name, "Work weeks");
    assert_eq!(
        t.blocks
            .iter()
            .map(|b| (b.weekday, b.start.as_str(), b.label.as_str()))
            .collect::<Vec<_>>(),
        vec![(4, "07:00", "Work"), (6, "07:00", "Work")],
        "trimmed and sorted by weekday"
    );
    assert!(s
        .save_template(
            None,
            "A".into(),
            vec![b(0, "07:00", "08:00", "x"); 100],
            false
        )
        .is_ok());
    // Names are unique ignoring case (also on rename), but a template may keep its own name.
    assert_eq!(bad(&mut s, "WORK WEEKS", vec![]), "conflict");
    assert_eq!(
        s.save_template(Some(t.id), "a".into(), vec![], false)
            .unwrap_err()
            .code(),
        "conflict"
    );
    let r = s
        .save_template(Some(t.id), "work weeks".into(), vec![], false)
        .unwrap();
    assert_eq!(
        (r.id, r.name.as_str(), r.blocks.len()),
        (t.id, "work weeks", 0)
    );
    assert_eq!(
        s.save_template(Some(999), "Z".into(), vec![], false)
            .unwrap_err()
            .code(),
        "not_found"
    );
    s.delete_template(t.id).unwrap();
    assert_eq!(s.delete_template(t.id).unwrap_err().code(), "not_found");
    assert_eq!(s.list_templates().unwrap().len(), 1);
}

#[test]
fn only_one_default_template() {
    let (mut s, _) = setup(at(2026, 12, 12, 10, 0));
    let a = s.save_template(None, "A".into(), vec![], true).unwrap();
    let bt = s.save_template(None, "B".into(), vec![], true).unwrap();
    let defaults = |s: &Store| {
        s.list_templates()
            .unwrap()
            .into_iter()
            .filter(|t| t.is_default)
            .map(|t| t.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(defaults(&s), vec![bt.id]);
    s.save_template(Some(a.id), "A".into(), vec![], true)
        .unwrap();
    assert_eq!(defaults(&s), vec![a.id]);
    s.save_template(Some(a.id), "A".into(), vec![], false)
        .unwrap();
    assert!(defaults(&s).is_empty());
    assert_eq!(
        s.list_templates()
            .unwrap()
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        vec!["A", "B"]
    );
}

// ---------------------------------------------------------------- weeks

#[test]
fn default_template_fallback_versus_customised_weeks() {
    let (mut s, _) = setup(at(2026, 12, 12, 10, 0));
    let w = s.week_schedule(day(2026, 12, 12)).unwrap();
    assert_eq!(
        (w.week_monday, w.source),
        (day(2026, 12, 7), WeekSource::Empty)
    );
    assert!(w.blocks.is_empty());

    let t = s
        .save_template(None, "Work".into(), work_weekends(), true)
        .unwrap();
    let w = s.week_schedule(day(2026, 12, 9)).unwrap();
    assert_eq!(w.source, WeekSource::Default);
    assert_eq!(
        (w.template_id, w.template_name.as_deref()),
        (Some(t.id), Some("Work"))
    );
    assert_eq!(w.blocks.len(), 3);
    assert!(w.blocks.iter().all(|b| b.id.is_none()));
    assert_eq!(w.blocks[0].date, day(2026, 12, 11));
    assert_eq!(w.blocks[0].weekday, 4);
    assert_eq!(w.blocks[0].start_utc, at(2026, 12, 11, 7, 0));
    assert_eq!(w.blocks[0].end_utc, at(2026, 12, 11, 15, 0));

    // Customise this week only (week of a Sunday normalises to its ISO Monday).
    let c = s
        .set_week_blocks(day(2026, 12, 13), vec![b(0, "09:00", "17:00", "Uni")])
        .unwrap();
    assert_eq!(
        (c.week_monday, c.source, c.template_id),
        (day(2026, 12, 7), WeekSource::Custom, None)
    );
    assert_eq!(c.blocks.len(), 1);
    assert!(c.blocks[0].id.is_some());
    assert_eq!(c.blocks[0].date, day(2026, 12, 7));
    let next = s.week_schedule(day(2026, 12, 14)).unwrap();
    assert_eq!(
        next.source,
        WeekSource::Default,
        "other weeks still use the default"
    );

    // An explicitly empty week (holiday) stays empty instead of falling back.
    let h = s.set_week_blocks(day(2026, 12, 21), vec![]).unwrap();
    assert_eq!((h.source, h.blocks.len()), (WeekSource::Custom, 0));

    let r = s.reset_week(day(2026, 12, 10)).unwrap();
    assert_eq!((r.source, r.blocks.len()), (WeekSource::Default, 3));

    // Commitments across the three weeks: default, default, holiday.
    let all = s
        .commitments_between(day(2026, 12, 7), day(2026, 12, 27))
        .unwrap();
    assert_eq!(all.len(), 6);
    assert!(all.windows(2).all(|w| w[0].start_utc <= w[1].start_utc));
    assert!(all.iter().all(|b| b.date <= day(2026, 12, 20)));
    let part = s
        .commitments_between(day(2026, 12, 12), day(2026, 12, 18))
        .unwrap();
    assert_eq!(
        part.iter().map(|b| b.date).collect::<Vec<_>>(),
        vec![day(2026, 12, 12), day(2026, 12, 13), day(2026, 12, 18)]
    );
    assert_eq!(
        s.commitments_between(day(2026, 12, 2), day(2026, 12, 1))
            .unwrap_err()
            .code(),
        "invalid"
    );
    assert!(s
        .commitments_between(day(2026, 1, 1), day(2027, 2, 5))
        .is_ok());
    assert_eq!(
        s.commitments_between(day(2026, 1, 1), day(2027, 2, 6))
            .unwrap_err()
            .code(),
        "invalid"
    );
}

#[test]
fn apply_template_to_weeks_then_edit_reset_and_delete() {
    let (mut s, _) = setup(at(2026, 12, 12, 10, 0));
    let t = s
        .save_template(None, "Work".into(), work_weekends(), false)
        .unwrap();
    for bad in [0, 53] {
        assert_eq!(
            s.apply_template_to_weeks(day(2026, 12, 14), bad, t.id)
                .unwrap_err()
                .code(),
            "invalid"
        );
    }
    assert_eq!(
        s.apply_template_to_weeks(day(2026, 12, 14), 2, 999)
            .unwrap_err()
            .code(),
        "not_found"
    );
    let ws = s
        .apply_template_to_weeks(day(2026, 12, 16), 3, t.id)
        .unwrap();
    assert_eq!(
        ws.iter().map(|w| w.week_monday).collect::<Vec<_>>(),
        vec![day(2026, 12, 14), day(2026, 12, 21), day(2026, 12, 28)]
    );
    for w in &ws {
        assert_eq!(
            (w.source, w.template_id),
            (WeekSource::Template, Some(t.id))
        );
        assert_eq!(w.template_name.as_deref(), Some("Work"));
        assert_eq!(w.blocks.len(), 3);
        assert!(w.blocks.iter().all(|b| b.id.is_some()));
    }
    // Last week spans the new year: Fri 1 Jan 2027 is a work day.
    assert_eq!(ws[2].blocks[0].date, day(2027, 1, 1));
    assert_eq!(
        s.week_schedule(day(2027, 1, 4)).unwrap().source,
        WeekSource::Empty
    );
    let one = s.apply_template_to_week(day(2027, 1, 4), t.id).unwrap();
    assert_eq!(one.source, WeekSource::Template);

    // Editing a copied week makes it custom; editing the template does not touch copies.
    let e = s
        .set_week_blocks(day(2026, 12, 21), vec![b(4, "07:00", "12:00", "Work")])
        .unwrap();
    assert_eq!((e.source, e.template_id), (WeekSource::Custom, None));
    s.save_template(Some(t.id), "Work".into(), vec![], false)
        .unwrap();
    assert_eq!(s.week_schedule(day(2026, 12, 14)).unwrap().blocks.len(), 3);

    // Deleting the template keeps the copied weeks (now custom).
    s.delete_template(t.id).unwrap();
    let w = s.week_schedule(day(2026, 12, 14)).unwrap();
    assert_eq!(
        (w.source, w.template_id, w.blocks.len()),
        (WeekSource::Custom, None, 3)
    );

    let r = s.reset_week(day(2026, 12, 14)).unwrap();
    assert_eq!(r.source, WeekSource::Empty);
}

#[test]
fn save_week_as_template_copies_blocks() {
    let (mut s, _) = setup(at(2026, 12, 12, 10, 0));
    s.set_week_blocks(
        day(2026, 12, 7),
        vec![
            b(2, "18:00", "20:00", "Gym"),
            b(4, "22:00", "06:00", "Night shift"),
        ],
    )
    .unwrap();
    let t = s
        .save_week_as_template(day(2026, 12, 9), "Nights".into())
        .unwrap();
    assert!(!t.is_default);
    assert_eq!(
        t.blocks
            .iter()
            .map(|b| (
                b.weekday,
                b.start.as_str(),
                b.end.as_str(),
                b.label.as_str()
            ))
            .collect::<Vec<_>>(),
        vec![
            (2, "18:00", "20:00", "Gym"),
            (4, "22:00", "06:00", "Night shift")
        ]
    );
    assert_eq!(
        s.save_week_as_template(day(2026, 12, 9), "nights".into())
            .unwrap_err()
            .code(),
        "conflict"
    );
}

#[test]
fn overnight_blocks_end_the_next_day() {
    let (mut s, _) = setup(at(2026, 12, 12, 10, 0));
    // Sunday night shift runs into the next (ISO) week.
    s.save_template(
        None,
        "N".into(),
        vec![b(6, "22:00", "06:00", "Night")],
        true,
    )
    .unwrap();
    let w = s.week_schedule(day(2026, 12, 7)).unwrap();
    let n = &w.blocks[0];
    assert_eq!(n.date, day(2026, 12, 13));
    assert_eq!(n.start_utc, at(2026, 12, 13, 22, 0));
    assert_eq!(n.end_utc, at(2026, 12, 14, 6, 0));
    // It belongs to the day it starts on.
    assert!(s
        .commitments_between(day(2026, 12, 14), day(2026, 12, 14))
        .unwrap()
        .is_empty());
    // A deadline at 05:00 on Monday falls inside it.
    let c = s
        .check_deadline(day(2026, 12, 14), Some("05:00".into()))
        .unwrap();
    assert_eq!(kinds(&c), vec![ConflictKind::Overlaps]);
    assert_eq!(
        c[0].message,
        "Due 05:00 Mon falls during Night (22:00\u{2013}06:00)"
    );
    // Date-only deadline on Monday: the Sunday-night block runs into Monday morning.
    assert_eq!(
        kinds(&s.check_deadline(day(2026, 12, 14), None).unwrap()),
        vec![ConflictKind::SameDay]
    );
}

#[test]
fn dst_week_resolution_europe_london() {
    // Clocks go forward on Sunday 29 Mar 2026 at 01:00 GMT -> 02:00 BST.
    let (mut s, _) = setup(at(2026, 3, 25, 10, 0));
    s.set_week_blocks(
        day(2026, 3, 25),
        vec![
            b(4, "09:00", "17:00", "Work"),     // Fri, GMT
            b(5, "22:00", "06:00", "Night"),    // Sat -> Sun, across the change
            b(6, "01:30", "04:00", "Gap"),      // starts in the nonexistent hour
            b(6, "09:00", "17:00", "Work Sun"), // BST
        ],
    )
    .unwrap();
    let w = s.week_schedule(day(2026, 3, 29)).unwrap();
    assert_eq!(w.week_monday, day(2026, 3, 23));
    let by = |l: &str| w.blocks.iter().find(|b| b.label == l).unwrap().clone();
    let fri = by("Work");
    assert_eq!(
        (fri.start_utc, fri.end_utc),
        (at(2026, 3, 27, 9, 0), at(2026, 3, 27, 17, 0))
    );
    let night = by("Night");
    assert_eq!(night.start_utc, at(2026, 3, 28, 22, 0));
    assert_eq!(night.end_utc, at(2026, 3, 29, 5, 0), "06:00 BST");
    assert_eq!((night.end_utc - night.start_utc).num_hours(), 7);
    let gap = by("Gap");
    assert_eq!(
        gap.start_utc,
        at(2026, 3, 29, 1, 0),
        "01:30 does not exist: 02:00 BST"
    );
    assert_eq!(gap.end_utc, at(2026, 3, 29, 3, 0));
    let sun = by("Work Sun");
    assert_eq!(
        (sun.start_utc, sun.end_utc),
        (at(2026, 3, 29, 8, 0), at(2026, 3, 29, 16, 0))
    );
    // A deadline at 08:30 BST on Sunday: the Sunday shift starts 30 minutes later.
    let c = s
        .check_deadline(day(2026, 3, 29), Some("08:30".into()))
        .unwrap();
    assert_eq!(kinds(&c), vec![ConflictKind::Tight, ConflictKind::SameDay]);
    assert_eq!(c[0].block.label, "Work Sun");
    assert_eq!(c[1].block.label, "Gap");
}

// ---------------------------------------------------------------- conflicts

#[test]
fn user_example_conflicts() {
    let (mut s, _) = setup(at(2026, 12, 12, 10, 0));
    s.save_template(None, "Work".into(), work_weekends(), true)
        .unwrap();
    let fri = day(2026, 12, 18);

    // Due 08:00 Friday while working 07:00-15:00.
    let c = s.check_deadline(fri, Some("08:00".into())).unwrap();
    assert_eq!(kinds(&c), vec![ConflictKind::Overlaps]);
    assert_eq!(
        c[0].message,
        "Due 08:00 Fri falls during Work (07:00\u{2013}15:00)"
    );
    assert_eq!(c[0].block.date, fri);
    assert!(!c[0].message.contains("Secret"));
    // The block's start is inclusive, its end exclusive.
    assert_eq!(
        kinds(&s.check_deadline(fri, Some("07:00".into())).unwrap()),
        vec![ConflictKind::Overlaps]
    );
    assert_eq!(
        kinds(&s.check_deadline(fri, Some("15:00".into())).unwrap()),
        vec![ConflictKind::Tight]
    );
    assert_eq!(
        kinds(&s.check_deadline(fri, Some("17:00".into())).unwrap()),
        vec![ConflictKind::SameDay]
    );
    // Date-only deadline: same day.
    let c = s.check_deadline(fri, None).unwrap();
    assert_eq!(kinds(&c), vec![ConflictKind::SameDay]);
    assert_eq!(c[0].message, "You have Work (07:00\u{2013}15:00) that day");
    assert_eq!(
        kinds(&s.check_deadline(fri, Some("  ".into())).unwrap()),
        vec![ConflictKind::SameDay]
    );
    // No work on Thursday.
    assert!(s
        .check_deadline(day(2026, 12, 17), Some("08:00".into()))
        .unwrap()
        .is_empty());
    assert_eq!(
        s.check_deadline(fri, Some("8am".into()))
            .unwrap_err()
            .code(),
        "invalid"
    );

    // Work 09:00-17:00, due 08:30: work starts soon after the deadline.
    s.set_week_blocks(fri, vec![b(4, "09:00", "17:00", "Work")])
        .unwrap();
    let c = s.check_deadline(fri, Some("08:30".into())).unwrap();
    assert_eq!(kinds(&c), vec![ConflictKind::Tight]);
    assert_eq!(
        c[0].message,
        "Work (09:00\u{2013}17:00) starts soon after 08:30"
    );
    assert_eq!(
        kinds(&s.check_deadline(fri, Some("07:30".into())).unwrap()),
        vec![ConflictKind::SameDay]
    );
}

#[test]
fn conflicts_sorted_overlaps_tight_same_day() {
    let (mut s, _) = setup(at(2026, 12, 12, 10, 0));
    let fri = day(2026, 12, 18);
    s.set_week_blocks(
        fri,
        vec![
            b(4, "18:00", "20:00", "Class"),
            b(4, "06:00", "07:30", "Work"),
            b(4, "07:45", "12:00", "Lab"),
            b(3, "23:00", "01:00", "Late"), // Thursday night, ends before
        ],
    )
    .unwrap();
    let c = s.check_deadline(fri, Some("08:00".into())).unwrap();
    assert_eq!(
        c.iter()
            .map(|c| (c.kind, c.block.label.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (ConflictKind::Overlaps, "Lab"),
            (ConflictKind::Tight, "Work"),
            (ConflictKind::SameDay, "Class"),
        ]
    );
    assert_eq!(
        c[1].message,
        "Work (06:00\u{2013}07:30) leaves little time before 08:00"
    );
    let c = s.check_deadline(fri, Some("00:30".into())).unwrap();
    assert_eq!(c[0].kind, ConflictKind::Overlaps);
    assert_eq!(c[0].block.label, "Late");
}

// ---------------------------------------------------------------- widget / agenda / day detail

#[test]
fn widget_commitments_and_occurrence_conflicts() {
    // Friday 18 Dec, 06:00.
    let (mut s, _) = setup(at(2026, 12, 18, 6, 0));
    s.save_template(None, "Work".into(), work_weekends(), true)
        .unwrap();
    let timed = s
        .create_task(once(Section::Daily, None, Some("08:00")))
        .unwrap();
    let date_only = s
        .create_task(once(Section::Weekly, Some(day(2026, 12, 19)), None))
        .unwrap();
    let plain = s.create_task(once(Section::Daily, None, None)).unwrap();
    let mut rec = once(Section::Daily, None, Some("20:00"));
    rec.schedule.frequency = Frequency::Daily;
    rec.schedule.recurring = true;
    let recurring = s.create_task(rec).unwrap();

    let v = s.widget_view().unwrap();
    assert_eq!(v.commitments_today.len(), 1);
    assert_eq!(v.commitments_today[0].label, "Work");
    assert_eq!(v.commitments_today[0].date, day(2026, 12, 18));
    let o = find(&v, timed.id);
    assert_eq!(kinds(&o.conflicts), vec![ConflictKind::Overlaps]);
    assert_eq!(
        o.conflicts[0].message,
        "Due 08:00 Fri falls during Work (07:00\u{2013}15:00)"
    );
    assert_eq!(
        kinds(&find(&v, date_only.id).conflicts),
        vec![ConflictKind::SameDay]
    );
    assert_eq!(
        find(&v, date_only.id).conflicts[0].block.date,
        day(2026, 12, 19)
    );
    assert!(
        find(&v, plain.id).conflicts.is_empty(),
        "end-of-period deadline"
    );
    assert_eq!(
        kinds(&find(&v, recurring.id).conflicts),
        vec![ConflictKind::SameDay]
    );

    // Completed and overdue occurrences carry no conflicts.
    let occ = find(&v, timed.id).id;
    s.complete_occurrence(occ).unwrap();
    assert!(find(&s.widget_view().unwrap(), timed.id)
        .conflicts
        .is_empty());

    // Day detail lists the day's commitments; an off day has none.
    assert_eq!(
        s.day_detail(day(2026, 12, 18)).unwrap().commitments.len(),
        1
    );
    assert!(s
        .day_detail(day(2026, 12, 17))
        .unwrap()
        .commitments
        .is_empty());
}

#[test]
fn commitments_today_follow_the_productivity_date() {
    let (mut s, clock) = setup(at(2026, 12, 19, 2, 0)); // Sat 02:00
    s.set_week_blocks(
        day(2026, 12, 14),
        vec![b(4, "09:00", "17:00", "Fri"), b(5, "09:00", "17:00", "Sat")],
    )
    .unwrap();
    let mut st = s.settings().clone();
    st.general.daily_reset_time = "04:00".into();
    s.save_settings(st).unwrap();
    let v = s.widget_view().unwrap();
    assert_eq!(v.productivity_date, day(2026, 12, 18));
    assert_eq!(v.commitments_today[0].label, "Fri");
    clock.set(at(2026, 12, 19, 5, 0));
    assert_eq!(s.widget_view().unwrap().commitments_today[0].label, "Sat");
}

#[test]
fn week_agenda_lists_deadlines_and_long_range_tasks() {
    // Saturday 12 Dec 2026: uni assignment due 1 Jan.
    let (mut s, _) = setup(at(2026, 12, 12, 10, 0));
    s.save_template(None, "Work".into(), work_weekends(), true)
        .unwrap();
    let uni = s
        .create_task(once(Section::Monthly, Some(day(2027, 1, 1)), None))
        .unwrap();
    let soon = s
        .create_task(once(Section::Daily, Some(day(2026, 12, 13)), Some("08:00")))
        .unwrap();
    let tonight = s.create_task(once(Section::Daily, None, None)).unwrap();
    let next_week = s
        .create_task(once(Section::Weekly, Some(day(2026, 12, 16)), None))
        .unwrap();

    let a = s.week_agenda(day(2026, 12, 12)).unwrap();
    assert_eq!(a.schedule.week_monday, day(2026, 12, 7));
    assert_eq!(a.schedule.source, WeekSource::Default);
    let ids: Vec<Id> = a.deadlines.iter().map(|o| o.task_id).collect();
    assert_eq!(
        ids,
        vec![tonight.id, soon.id],
        "sorted by deadline; Saturday before Sunday 08:00"
    );
    let soon_occ = a.deadlines.iter().find(|o| o.task_id == soon.id).unwrap();
    assert_eq!(kinds(&soon_occ.conflicts), vec![ConflictKind::Overlaps]);
    let later: Vec<Id> = a.later.iter().map(|o| o.task_id).collect();
    assert_eq!(later, vec![next_week.id, uni.id]);
    // 1 Jan 2027 is a Friday: a work day.
    let u = a.later.iter().find(|o| o.task_id == uni.id).unwrap();
    assert_eq!(kinds(&u.conflicts), vec![ConflictKind::SameDay]);
    assert_eq!(u.conflicts[0].block.date, day(2027, 1, 1));

    let b2 = s.week_agenda(day(2026, 12, 30)).unwrap();
    assert_eq!(
        b2.deadlines.iter().map(|o| o.task_id).collect::<Vec<_>>(),
        vec![uni.id]
    );
    assert!(b2.later.is_empty());
}

// ---------------------------------------------------------------- long-range due dates

#[test]
fn long_range_one_off_in_monthly_section() {
    let (mut s, clock) = setup(at(2026, 12, 12, 10, 0));
    let t = s
        .create_task(once(Section::Monthly, Some(day(2027, 1, 1)), None))
        .unwrap();
    let monthly = |s: &Store| {
        let v = s.widget_view().unwrap();
        let sec = v
            .sections
            .into_iter()
            .find(|x| x.section == Section::Monthly)
            .unwrap();
        (sec.items, sec.overdue)
    };
    let (items, overdue) = monthly(&s);
    assert!(overdue.is_empty());
    let o = items
        .iter()
        .find(|o| o.task_id == t.id)
        .expect("visible on 12 Dec");
    assert!(!o.from_earlier_period);
    assert_eq!(o.state, OccurrenceState::Pending);
    assert_eq!(o.effective_deadline_utc, at(2027, 1, 2, 0, 0));

    clock.set(at(2026, 12, 31, 23, 0));
    s.reconcile().unwrap();
    assert!(monthly(&s).0.iter().any(|o| o.task_id == t.id));

    // New Year's Day: the December period has ended but the task is still due today.
    clock.set(at(2027, 1, 1, 9, 0));
    let r = s.reconcile().unwrap();
    assert_eq!(r.missed, 0);
    let (items, overdue) = monthly(&s);
    let o = items
        .iter()
        .find(|o| o.task_id == t.id)
        .expect("visible on 1 Jan");
    assert!(o.from_earlier_period);
    assert_eq!(o.state, OccurrenceState::Pending);
    assert!(overdue.is_empty());

    clock.set(at(2027, 1, 1, 23, 59));
    assert_eq!(
        s.reconcile().unwrap().missed,
        0,
        "not missed before the end of 1 Jan"
    );
    clock.set(at(2027, 1, 2, 0, 0));
    assert_eq!(s.reconcile().unwrap().missed, 1, "missed after 1 Jan");
    let lib = s
        .query_library(&LibraryQuery {
            task_id: Some(t.id),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(lib.items[0].outcome, Outcome::Missed);
}

#[test]
fn one_off_with_due_date_works_in_every_section() {
    for section in [Section::Daily, Section::Weekly, Section::Monthly] {
        let (mut s, clock) = setup(at(2026, 12, 12, 10, 0));
        let t = s
            .create_task(once(section, Some(day(2027, 1, 1)), Some("17:00")))
            .unwrap();
        for now in [
            at(2026, 12, 12, 10, 0),
            at(2026, 12, 20, 10, 0),
            at(2027, 1, 1, 16, 0),
        ] {
            clock.set(now);
            s.reconcile().unwrap();
            let v = s.widget_view().unwrap();
            let sec = v.sections.iter().find(|x| x.section == section).unwrap();
            let o = sec
                .items
                .iter()
                .find(|o| o.task_id == t.id)
                .unwrap_or_else(|| panic!("{section} visible at {now}"));
            assert_eq!(o.state, OccurrenceState::Pending, "{section} at {now}");
            assert_eq!(o.effective_deadline_utc, at(2027, 1, 1, 17, 0));
        }
        clock.set(at(2027, 1, 2, 0, 0));
        assert_eq!(s.reconcile().unwrap().missed, 1, "{section}");
    }
}

// ---------------------------------------------------------------- migration

#[test]
fn migration_v1_to_v2_keeps_existing_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("slate.sqlite3");
    let clock = Arc::new(FixedClock::new(at(2026, 12, 12, 10, 0)));
    let task_id = {
        let mut s = Store::open_with_clock(&path, clock.clone()).unwrap();
        s.set_timezone_override(Some(London));
        s.create_category("Uni", None).unwrap();
        let t = s
            .create_task(once(Section::Monthly, Some(day(2027, 1, 1)), None))
            .unwrap();
        // Turn the file back into a v1 database.
        s.conn()
            .execute_batch(
                "DROP TABLE schedule_events; DROP TABLE notes; DROP TABLE week_blocks; DROP TABLE schedule_weeks; DROP TABLE template_blocks;
                 DROP TABLE schedule_templates; DELETE FROM schema_migrations WHERE version >= 2;
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        t.id
    };
    let mut s = Store::open_with_clock(&path, clock).unwrap();
    s.set_timezone_override(Some(London));
    assert_eq!(
        s.schema_version().unwrap(),
        crate::db::CURRENT_SCHEMA_VERSION
    );
    assert_eq!(s.list_categories().unwrap()[0].name, "Uni");
    assert_eq!(s.get_task(task_id).unwrap().title, "Secret title");
    assert!(s.list_templates().unwrap().is_empty());
    assert_eq!(
        s.week_schedule(day(2026, 12, 12)).unwrap().source,
        WeekSource::Empty
    );
    s.save_template(None, "Work".into(), work_weekends(), true)
        .unwrap();
    assert_eq!(s.week_schedule(day(2026, 12, 12)).unwrap().blocks.len(), 3);
}

#[test]
fn overnight_sunday_shift_carries_into_next_weeks_monday() {
    let (mut s, _) = setup(at(2026, 12, 12, 10, 0));
    let mut night = b(6, "20:00", "09:00", "Shift");
    night.color = crate::models::EventColor::Pink;
    s.set_week_blocks(day(2026, 12, 14), vec![night]).unwrap();
    // Sunday 20 Dec 20:00 -> Monday 21 Dec 09:00 (next ISO week).
    let sun = s.commitments_on(day(2026, 12, 20)).unwrap();
    assert_eq!(sun.len(), 1);
    let mon = s.commitments_on(day(2026, 12, 21)).unwrap();
    assert_eq!(mon.len(), 1, "Monday shows the shift that ends at 09:00");
    assert_eq!(mon[0].date, day(2026, 12, 20));
    assert_eq!(mon[0].end, "09:00");
    assert_eq!(mon[0].color, crate::models::EventColor::Pink);
    assert!(s.commitments_on(day(2026, 12, 22)).unwrap().is_empty());
    // A Monday 08:00 deadline falls inside it.
    let c = s
        .check_deadline(day(2026, 12, 21), Some("08:00".into()))
        .unwrap();
    assert_eq!(kinds(&c), vec![ConflictKind::Overlaps]);
    // The colour survives a round trip through the stored week.
    let w = s.week_schedule(day(2026, 12, 14)).unwrap();
    assert_eq!(w.blocks[0].color, crate::models::EventColor::Pink);
}

#[test]
fn block_ending_at_midnight_does_not_touch_next_day() {
    let (mut s, _) = setup(at(2026, 12, 12, 10, 0));
    s.set_week_blocks(day(2026, 12, 14), vec![b(0, "18:00", "00:00", "Evening")])
        .unwrap();
    assert!(s.commitments_on(day(2026, 12, 15)).unwrap().is_empty());
}

// ---------------------------------------------------------------- one-off events

fn exam(s: &mut Store, date: NaiveDate, start: &str, end: &str) -> ScheduleBlock {
    s.add_event(
        date,
        start.into(),
        end.into(),
        " Exam ".into(),
        EventColor::Blue,
    )
    .unwrap()
}

#[test]
fn one_off_event_lays_over_the_week_and_survives_week_changes() {
    let (mut s, _) = setup(at(2026, 12, 12, 10, 0));
    let t = s
        .save_template(None, "Work".into(), work_weekends(), true)
        .unwrap();
    // Wednesday 16 Dec 2026.
    let e = exam(&mut s, day(2026, 12, 16), "09:30", "12:00");
    assert_eq!((e.id, e.weekday, e.label.as_str()), (None, 2, "Exam"));
    assert!(e.event_id.is_some());
    assert_eq!(e.start_utc, at(2026, 12, 16, 9, 30));

    let w = s.week_schedule(day(2026, 12, 14)).unwrap();
    assert_eq!(
        w.source,
        WeekSource::Default,
        "an event does not customise the week"
    );
    assert_eq!(w.blocks.len(), 4);
    assert_eq!(w.blocks[0].event_id, e.event_id);
    assert_eq!(w.blocks[0].color, EventColor::Blue);
    assert!(s.week_schedule(day(2026, 12, 21)).unwrap().blocks.len() == 3);

    // Editing, applying a template and resetting the week all keep it.
    let c = s
        .set_week_blocks(day(2026, 12, 14), vec![b(0, "09:00", "10:00", "Uni")])
        .unwrap();
    assert_eq!((c.source, c.blocks.len()), (WeekSource::Custom, 2));
    s.apply_template_to_week(day(2026, 12, 14), t.id).unwrap();
    let r = s.reset_week(day(2026, 12, 14)).unwrap();
    assert_eq!((r.source, r.blocks.len()), (WeekSource::Default, 4));
    assert!(r.blocks.iter().any(|b| b.event_id == e.event_id));

    // "Save as template" leaves it out.
    let saved = s
        .save_week_as_template(day(2026, 12, 14), "Copy".into())
        .unwrap();
    assert_eq!(saved.blocks.len(), 3);
    assert!(saved.blocks.iter().all(|b| b.label == "Work"));

    // Calendar range and day detail see it.
    let range = s
        .commitments_between(day(2026, 12, 16), day(2026, 12, 16))
        .unwrap();
    assert_eq!(range.len(), 1);
    assert_eq!(
        s.day_detail(day(2026, 12, 16)).unwrap().commitments.len(),
        1
    );

    s.delete_event(e.event_id.unwrap()).unwrap();
    assert_eq!(s.week_schedule(day(2026, 12, 14)).unwrap().blocks.len(), 3);
    assert_eq!(
        s.delete_event(e.event_id.unwrap()).unwrap_err().code(),
        "not_found"
    );
}

#[test]
fn one_off_event_validation() {
    let (mut s, _) = setup(at(2026, 12, 12, 10, 0));
    let d = day(2026, 12, 16);
    let bad = |s: &mut Store, start: &str, end: &str, label: &str| {
        s.add_event(d, start.into(), end.into(), label.into(), EventColor::Slate)
            .unwrap_err()
            .code()
    };
    assert_eq!(bad(&mut s, "9:00", "10:00", "Exam"), "invalid");
    assert_eq!(bad(&mut s, "09:00", "09:00", "Exam"), "invalid");
    assert_eq!(bad(&mut s, "09:00", "10:00", "  "), "invalid");
    assert_eq!(bad(&mut s, "09:00", "10:00", &"x".repeat(81)), "invalid");
    assert!(s.commitments_between(d, d).unwrap().is_empty());
}

#[test]
fn one_off_event_conflicts_and_overnight_carry_over() {
    let (mut s, clock) = setup(at(2026, 12, 12, 10, 0));
    exam(&mut s, day(2026, 12, 16), "09:00", "12:00");
    let c = s
        .check_deadline(day(2026, 12, 16), Some("10:00".into()))
        .unwrap();
    assert_eq!(kinds(&c), vec![ConflictKind::Overlaps]);
    assert_eq!(
        c[0].message,
        "Due 10:00 Wed falls during Exam (09:00\u{2013}12:00)"
    );
    assert_eq!(
        kinds(&s.check_deadline(day(2026, 12, 16), None).unwrap()),
        vec![ConflictKind::SameDay]
    );

    // A Sunday-night event runs into the next ISO week's Monday.
    exam(&mut s, day(2026, 12, 20), "22:00", "02:00");
    let mon = s.commitments_on(day(2026, 12, 21)).unwrap();
    assert_eq!(mon.len(), 1);
    assert_eq!(
        (mon[0].date, mon[0].end.as_str()),
        (day(2026, 12, 20), "02:00")
    );
    assert_eq!(
        kinds(
            &s.check_deadline(day(2026, 12, 21), Some("01:00".into()))
                .unwrap()
        ),
        vec![ConflictKind::Overlaps]
    );
    // An explicitly empty week still shows the event, and so does the widget on the day.
    s.set_week_blocks(day(2026, 12, 14), vec![]).unwrap();
    clock.set(at(2026, 12, 16, 8, 0));
    let v = s.widget_view().unwrap();
    assert_eq!(v.commitments_today.len(), 1);
    assert_eq!(v.commitments_today[0].label, "Exam");
}
