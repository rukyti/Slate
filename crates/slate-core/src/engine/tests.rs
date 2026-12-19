//! Store-level engine tests with a fixed clock and a fixed timezone.
use std::sync::Arc;

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use chrono_tz::Europe::London;

use crate::db::Store;
use crate::engine::rows::{map_occurrence, OCC_SELECT};
use crate::error::CoreError;
use crate::models::*;
use crate::time::FixedClock;

fn at(y: i32, m: u32, d: u32, h: u32, mi: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, m, d, h, mi, 0).unwrap()
}
fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// London in December == UTC, which keeps expectations readable. 12 Dec 2026 is a Saturday.
fn setup(now: DateTime<Utc>) -> (Store, Arc<FixedClock>) {
    let clock = Arc::new(FixedClock::new(now));
    let mut s = Store::open_in_memory(clock.clone()).unwrap();
    s.set_timezone_override(Some(London));
    (s, clock)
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

fn new_task(title: &str, section: Section, schedule: ScheduleSpec) -> NewTask {
    NewTask {
        title: title.into(),
        notes: String::new(),
        section,
        priority: Priority::Normal,
        category_id: None,
        schedule,
    }
}

fn daily(s: &mut Store, title: &str) -> Task {
    s.create_task(new_task(title, Section::Daily, spec(Frequency::Daily)))
        .unwrap()
}

fn occs(s: &Store, task: Id) -> Vec<Occurrence> {
    let env = s.env();
    let mut st = s
        .conn
        .prepare(&format!(
            "{OCC_SELECT} WHERE o.task_id = ?1 ORDER BY o.scheduled_date"
        ))
        .unwrap();
    let v = st
        .query_map([task], |r| map_occurrence(r, env.now, env.today))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    v
}

fn count_events(s: &Store, task: Id, kind: &str) -> i64 {
    s.conn
        .query_row(
            "SELECT COUNT(*) FROM activity_events WHERE task_id = ?1 AND kind = ?2",
            rusqlite::params![task, kind],
            |r| r.get(0),
        )
        .unwrap()
}

fn set_settings(s: &mut Store, f: impl FnOnce(&mut Settings)) {
    let mut st = s.settings().clone();
    f(&mut st);
    s.save_settings(st).unwrap();
}

fn update(task_id: Id, scope: EditScope) -> TaskUpdate {
    TaskUpdate {
        task_id,
        scope,
        occurrence_id: None,
        title: None,
        notes: None,
        section: None,
        priority: None,
        category_id: None,
        clear_category: false,
        schedule: None,
    }
}

fn dates(v: &[Occurrence]) -> Vec<NaiveDate> {
    v.iter().map(|o| o.scheduled_date).collect()
}

// ---------------------------------------------------------------- creation & generation

#[test]
fn create_generates_todays_occurrence() {
    let (mut s, _c) = setup(at(2026, 12, 12, 10, 0));
    let t = daily(&mut s, "  Water plants  ");
    assert_eq!(t.title, "Water plants");
    assert_eq!(t.schedule.start_date, Some(day(2026, 12, 12)));
    assert!(!t.paused);
    let o = occs(&s, t.id);
    assert_eq!(dates(&o), vec![day(2026, 12, 12)]);
    assert_eq!(o[0].state, OccurrenceState::Pending);
    assert_eq!(o[0].effective_deadline_utc, at(2026, 12, 13, 0, 0));
    assert_eq!(count_events(&s, t.id, "created"), 1);
    let tz: String = s
        .conn
        .query_row("SELECT timezone FROM occurrences", [], |r| r.get(0))
        .unwrap();
    assert_eq!(tz, "Europe/London");
}

#[test]
fn create_validates_input_and_never_starts_in_the_past() {
    let (mut s, _c) = setup(at(2026, 12, 12, 10, 0));
    assert!(matches!(
        s.create_task(new_task("   ", Section::Daily, spec(Frequency::Daily))),
        Err(CoreError::Invalid(_))
    ));
    assert!(s
        .create_task(new_task(
            &"x".repeat(501),
            Section::Daily,
            spec(Frequency::Daily)
        ))
        .is_err());
    assert!(s
        .create_task(new_task(
            &"é".repeat(500),
            Section::Daily,
            spec(Frequency::Daily)
        ))
        .is_ok());
    let mut nt = new_task("n", Section::Daily, spec(Frequency::Daily));
    nt.notes = "a".repeat(10_001);
    assert!(s.create_task(nt).is_err());
    let mut nt = new_task("c", Section::Daily, spec(Frequency::Daily));
    nt.category_id = Some(999);
    assert!(matches!(s.create_task(nt), Err(CoreError::NotFound(_))));
    assert!(s
        .create_task(new_task("w", Section::Weekly, spec(Frequency::Daily)))
        .is_err());

    let mut sp = spec(Frequency::Daily);
    sp.start_date = Some(day(2026, 11, 1));
    let t = s.create_task(new_task("past", Section::Daily, sp)).unwrap();
    assert_eq!(t.schedule.start_date, Some(day(2026, 12, 12)));
    assert_eq!(dates(&occs(&s, t.id)), vec![day(2026, 12, 12)]);

    // Recurrence switched off => one-off in the chosen section.
    let mut sp = spec(Frequency::Weekly);
    sp.recurring = false;
    let t = s.create_task(new_task("one", Section::Weekly, sp)).unwrap();
    assert_eq!(t.schedule.frequency, Frequency::Once);
    let o = occs(&s, t.id);
    assert_eq!(
        (o[0].period_start, o[0].period_end),
        (day(2026, 12, 7), day(2026, 12, 14))
    );
}

#[test]
fn future_start_generates_nothing_until_then() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    let mut sp = spec(Frequency::Daily);
    sp.start_date = Some(day(2026, 12, 15));
    let t = s
        .create_task(new_task("later", Section::Daily, sp))
        .unwrap();
    assert!(occs(&s, t.id).is_empty());
    assert_eq!(
        s.next_scheduled_date(t.id).unwrap(),
        Some(day(2026, 12, 15))
    );
    c.set(at(2026, 12, 15, 9, 0));
    assert_eq!(s.reconcile().unwrap().created, 1);
    assert_eq!(dates(&occs(&s, t.id)), vec![day(2026, 12, 15)]);
}

#[test]
fn reconcile_twice_creates_no_duplicates() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    let t = daily(&mut s, "a");
    let r = s.reconcile().unwrap();
    assert_eq!(
        r,
        crate::engine::ReconcileReport {
            created: 0,
            missed: 0,
            day_changed: false
        }
    );
    c.set(at(2026, 12, 13, 0, 0));
    let r = s.reconcile().unwrap();
    assert_eq!((r.created, r.missed, r.day_changed), (1, 1, true));
    let r = s.reconcile().unwrap();
    assert_eq!((r.created, r.missed, r.day_changed), (0, 0, false));
    assert_eq!(occs(&s, t.id).len(), 2);
}

#[test]
fn app_closed_five_days_mark_missed() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    let t = daily(&mut s, "a");
    c.set(at(2026, 12, 16, 9, 0));
    let r = s.reconcile().unwrap();
    assert_eq!((r.created, r.missed), (4, 4));
    let o = occs(&s, t.id);
    assert_eq!(o.len(), 5);
    assert!(o[..4].iter().all(|x| x.outcome == Outcome::Missed));
    assert_eq!(o[4].outcome, Outcome::Pending);
    assert_eq!(count_events(&s, t.id, "missed"), 4);
    let resolved: String = s
        .conn
        .query_row(
            "SELECT resolved_utc FROM occurrences WHERE id = ?1",
            [o[0].id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(resolved, "2026-12-13T00:00:00Z");
    let w = s.widget_view().unwrap();
    assert_eq!(w.sections[0].items.len(), 1);
    assert!(w.sections[0].overdue.is_empty());
}

#[test]
fn lookback_is_capped() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    let t = daily(&mut s, "a");
    c.set(at(2028, 1, 20, 10, 0));
    let r = s.reconcile().unwrap();
    assert_eq!(r.created, 367);
    let o = occs(&s, t.id);
    assert_eq!(o[1].scheduled_date, day(2028, 1, 20) - Duration::days(366));
}

#[test]
fn carry_forward_misses_recurring_only_when_newer_exists() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    set_settings(&mut s, |st| {
        st.tasks.missed_behavior = MissedBehavior::CarryForward
    });
    let d = daily(&mut s, "daily");
    let once = s
        .create_task(new_task("once", Section::Daily, spec(Frequency::Once)))
        .unwrap();
    c.set(at(2026, 12, 14, 9, 0));
    let r = s.reconcile().unwrap();
    assert_eq!(r.missed, 2);
    let od = occs(&s, d.id);
    assert_eq!(
        od.iter().filter(|o| o.outcome == Outcome::Missed).count(),
        2
    );
    let oo = occs(&s, once.id);
    assert_eq!(oo[0].outcome, Outcome::Pending);
    assert_eq!(oo[0].state, OccurrenceState::Overdue);
    let w = s.widget_view().unwrap();
    let daily_sec = &w.sections[0];
    assert_eq!(
        daily_sec
            .overdue
            .iter()
            .map(|o| o.task_id)
            .collect::<Vec<_>>(),
        vec![once.id]
    );
    assert_eq!(daily_sec.items.len(), 1);
    // completing the carried one-off still works and counts as late
    let done = s.complete_occurrence(oo[0].id).unwrap();
    assert!(done.completed_late);
}

#[test]
fn keep_overdue_never_auto_misses() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    set_settings(&mut s, |st| {
        st.tasks.missed_behavior = MissedBehavior::KeepOverdue
    });
    let t = daily(&mut s, "a");
    c.set(at(2026, 12, 16, 9, 0));
    let r = s.reconcile().unwrap();
    assert_eq!((r.created, r.missed), (4, 0));
    let w = s.widget_view().unwrap();
    assert_eq!(w.sections[0].overdue.len(), 4);
    assert!(w.sections[0]
        .overdue
        .iter()
        .all(|o| o.is_overdue && o.from_earlier_period));
    assert_eq!(w.sections[0].items.len(), 1);
    assert_eq!((w.sections[0].completed, w.sections[0].total), (0, 1));
    assert!(occs(&s, t.id).iter().all(|o| o.outcome == Outcome::Pending));
}

#[test]
fn pause_resume_leaves_a_gap() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    let t = daily(&mut s, "a");
    c.set(at(2026, 12, 13, 8, 0));
    s.reconcile().unwrap();
    s.set_task_paused(t.id, true).unwrap();
    assert!(s.get_task(t.id).unwrap().paused);
    assert_eq!(s.next_scheduled_date(t.id).unwrap(), None);
    // today's untouched occurrence disappears
    assert_eq!(dates(&occs(&s, t.id)), vec![day(2026, 12, 12)]);
    c.set(at(2026, 12, 16, 8, 0));
    assert_eq!(s.reconcile().unwrap().created, 0);
    s.set_task_paused(t.id, false).unwrap();
    assert!(!s.get_task(t.id).unwrap().paused);
    s.reconcile().unwrap();
    assert_eq!(
        dates(&occs(&s, t.id)),
        vec![day(2026, 12, 12), day(2026, 12, 16)]
    );
    let revs = s.schedule_revisions(t.id).unwrap();
    assert_eq!(
        revs.iter()
            .map(|r| (r.effective_from, r.active))
            .collect::<Vec<_>>(),
        vec![
            (day(2026, 12, 12), true),
            (day(2026, 12, 13), false),
            (day(2026, 12, 16), true)
        ]
    );
    // pausing twice is a no-op
    s.set_task_paused(t.id, false).unwrap();
}

#[test]
fn pause_then_resume_same_day_restores_occurrence() {
    let (mut s, _c) = setup(at(2026, 12, 12, 10, 0));
    let t = daily(&mut s, "a");
    s.set_task_paused(t.id, true).unwrap();
    assert!(occs(&s, t.id).is_empty());
    s.set_task_paused(t.id, false).unwrap();
    assert_eq!(dates(&occs(&s, t.id)), vec![day(2026, 12, 12)]);
    assert_eq!(s.schedule_revisions(t.id).unwrap().len(), 1);
}

#[test]
fn archive_stops_generation_cancels_and_restore_revives() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    let w = s
        .create_task(new_task("weekly", Section::Weekly, spec(Frequency::Weekly)))
        .unwrap();
    let d = daily(&mut s, "daily");
    c.set(at(2026, 12, 14, 10, 0)); // Monday
    s.reconcile().unwrap();
    let wk = occs(&s, w.id);
    assert_eq!(dates(&wk), vec![day(2026, 12, 12), day(2026, 12, 14)]);
    // touch this week's occurrence so it is kept (cancelled) instead of deleted
    s.delay_occurrence(wk[1].id, DelayChoice::NextWeek, None)
        .unwrap();
    c.set(at(2026, 12, 16, 10, 0)); // Wednesday
    s.reconcile().unwrap();
    s.archive_task(w.id).unwrap();
    s.archive_task(d.id).unwrap();
    s.archive_task(d.id).unwrap(); // idempotent
    let wk = occs(&s, w.id);
    assert_eq!(wk[1].outcome, Outcome::Cancelled);
    assert!(wk[1].task_archived);
    // daily: today's untouched one deleted, earlier ones keep history
    let od = occs(&s, d.id);
    assert_eq!(od.last().unwrap().scheduled_date, day(2026, 12, 15));
    assert!(od.iter().all(|o| o.outcome != Outcome::Pending));
    let view = s.widget_view().unwrap();
    assert!(view
        .sections
        .iter()
        .all(|sec| sec.items.is_empty() && sec.overdue.is_empty()));
    assert!(
        s.list_tasks(&TaskListQuery {
            archived: true,
            ..Default::default()
        })
        .unwrap()
        .len()
            == 2
    );
    assert!(s.list_tasks(&TaskListQuery::default()).unwrap().is_empty());

    c.set(at(2026, 12, 20, 10, 0));
    assert_eq!(s.reconcile().unwrap().created, 0);
    assert_eq!(s.next_scheduled_date(d.id).unwrap(), None);

    s.restore_task(w.id).unwrap();
    let wk = occs(&s, w.id);
    assert_eq!(wk[1].outcome, Outcome::Pending); // delayed one is still actionable: revived
    assert_eq!(wk.len(), 2); // same week: no second occurrence
    s.restore_task(d.id).unwrap();
    assert_eq!(
        occs(&s, d.id).last().unwrap().scheduled_date,
        day(2026, 12, 20)
    );
    assert_eq!(count_events(&s, d.id, "restored"), 1);
}

// ---------------------------------------------------------------- edits

#[test]
fn edit_title_this_and_future_keeps_history() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    let t = daily(&mut s, "Old");
    let o = occs(&s, t.id);
    s.complete_occurrence(o[0].id).unwrap();
    c.set(at(2026, 12, 13, 10, 0));
    s.reconcile().unwrap();
    let mut u = update(t.id, EditScope::ThisAndFuture);
    u.title = Some("New".into());
    let t2 = s.update_task(u).unwrap();
    assert_eq!(t2.title, "New");
    let o = occs(&s, t.id);
    assert_eq!(o[0].title, "Old");
    assert_eq!(o[1].title, "New");
    c.set(at(2026, 12, 14, 10, 0));
    s.reconcile().unwrap();
    assert_eq!(occs(&s, t.id)[2].title, "New");
    assert_eq!(count_events(&s, t.id, "edited"), 1);
    assert_eq!(count_events(&s, t.id, "schedule_changed"), 0);
}

#[test]
fn edit_this_occurrence_only() {
    let (mut s, _c) = setup(at(2026, 12, 12, 10, 0));
    let t = daily(&mut s, "Base");
    let o = occs(&s, t.id);
    let mut u = update(t.id, EditScope::ThisOccurrence);
    assert!(s.update_task(u.clone()).is_err()); // occurrence required
    u.occurrence_id = Some(o[0].id);
    u.title = Some("Just today".into());
    let mut sp = spec(Frequency::Daily);
    sp.due_time = Some("15:00".into());
    u.schedule = Some(sp);
    let t2 = s.update_task(u).unwrap();
    assert_eq!(t2.title, "Base");
    assert_eq!(t2.schedule.due_time, None);
    let occ = s.get_occurrence(o[0].id).unwrap();
    assert_eq!(occ.title, "Just today");
    assert_eq!(occ.effective_deadline_utc, at(2026, 12, 12, 15, 0));
    assert_eq!(occ.original_deadline_utc, at(2026, 12, 13, 0, 0));
    assert_eq!(count_events(&s, t.id, "edited"), 1);
}

#[test]
fn edit_due_time_after_delay_keeps_delayed_day() {
    let (mut s, _c) = setup(at(2026, 12, 12, 10, 0));
    let t = daily(&mut s, "Base");
    let id = occs(&s, t.id)[0].id;
    s.delay_occurrence(id, DelayChoice::Tomorrow, None).unwrap();
    let mut u = update(t.id, EditScope::ThisOccurrence);
    u.occurrence_id = Some(id);
    let mut sp = spec(Frequency::Daily);
    sp.due_time = Some("15:00".into());
    u.schedule = Some(sp);
    s.update_task(u).unwrap();
    let occ = s.get_occurrence(id).unwrap();
    assert_eq!(occ.effective_deadline_utc, at(2026, 12, 13, 15, 0));
}

#[test]
fn reopening_an_ended_occurrence_keeps_it_pending() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    let t = daily(&mut s, "a");
    let id = occs(&s, t.id)[0].id;
    s.complete_occurrence(id).unwrap();
    c.set(at(2026, 12, 14, 9, 0));
    s.reconcile().unwrap();
    let o = s.uncomplete_occurrence(id).unwrap();
    assert_eq!(o.actionable_until_utc, at(2026, 12, 15, 0, 0));
    s.reconcile().unwrap();
    assert_eq!(s.get_occurrence(id).unwrap().outcome, Outcome::Pending);
    s.correct_occurrence(id, Outcome::Missed).unwrap();
    s.correct_occurrence(id, Outcome::Pending).unwrap();
    s.reconcile().unwrap();
    assert_eq!(s.get_occurrence(id).unwrap().outcome, Outcome::Pending);
}

#[test]
fn schedule_change_replaces_untouched_future_occurrences() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    let t = daily(&mut s, "a");
    let first = occs(&s, t.id)[0].id;
    s.complete_occurrence(first).unwrap();
    c.set(at(2026, 12, 13, 10, 0)); // Sunday
    s.reconcile().unwrap();
    let mut u = update(t.id, EditScope::ThisAndFuture);
    let mut sp = spec(Frequency::Daily);
    sp.weekdays = 1; // Mondays only
    u.schedule = Some(sp);
    let t2 = s.update_task(u).unwrap();
    assert_eq!(t2.schedule.weekdays, 1);
    assert_eq!(t2.schedule.start_date, Some(day(2026, 12, 12)));
    // Sunday's untouched occurrence is gone, Saturday's completed history stays.
    let o = occs(&s, t.id);
    assert_eq!(dates(&o), vec![day(2026, 12, 12)]);
    assert_eq!(o[0].outcome, Outcome::Completed);
    assert_eq!(
        s.next_scheduled_date(t.id).unwrap(),
        Some(day(2026, 12, 14))
    );
    let revs = s.schedule_revisions(t.id).unwrap();
    assert_eq!(revs.len(), 2);
    assert_eq!(revs[1].effective_from, day(2026, 12, 13));
    assert_eq!(count_events(&s, t.id, "schedule_changed"), 1);
    c.set(at(2026, 12, 21, 10, 0));
    s.reconcile().unwrap();
    assert_eq!(
        dates(&occs(&s, t.id)),
        vec![day(2026, 12, 12), day(2026, 12, 14), day(2026, 12, 21)]
    );

    // Same-day second edit replaces the revision instead of adding one; adding a due time
    // regenerates today's untouched occurrence with the new deadline.
    let mut u = update(t.id, EditScope::ThisAndFuture);
    let mut sp = spec(Frequency::Daily);
    sp.weekdays = 1;
    sp.due_time = Some("9:30".into());
    u.schedule = Some(sp);
    let t3 = s.update_task(u).unwrap();
    assert_eq!(t3.schedule.due_time.as_deref(), Some("09:30"));
    assert_eq!(s.schedule_revisions(t.id).unwrap().len(), 3);
    let o = occs(&s, t.id);
    assert_eq!(
        o.last().unwrap().effective_deadline_utc,
        at(2026, 12, 21, 9, 30)
    );
    assert!(o.last().unwrap().has_due_time);
    let mut u = update(t.id, EditScope::ThisAndFuture);
    let mut sp = spec(Frequency::Daily);
    sp.weekdays = 1;
    sp.due_time = Some("11:00".into());
    u.schedule = Some(sp);
    s.update_task(u).unwrap();
    assert_eq!(s.schedule_revisions(t.id).unwrap().len(), 3);
    assert_eq!(
        occs(&s, t.id).last().unwrap().effective_deadline_utc,
        at(2026, 12, 21, 11, 0)
    );
}

#[test]
fn section_change_moves_task() {
    let (mut s, _c) = setup(at(2026, 12, 12, 10, 0));
    let t = daily(&mut s, "a");
    let mut u = update(t.id, EditScope::ThisAndFuture);
    u.section = Some(Section::Weekly);
    assert!(s.update_task(u.clone()).is_err()); // daily schedule in weekly section
    u.schedule = Some(spec(Frequency::Weekly));
    let t2 = s.update_task(u).unwrap();
    assert_eq!(t2.section, Section::Weekly);
    let o = occs(&s, t.id);
    assert_eq!(o.len(), 1);
    assert_eq!(o[0].section, Section::Weekly);
    assert_eq!(o[0].period_end, day(2026, 12, 14));
}

// ---------------------------------------------------------------- actions

#[test]
fn delay_twice_then_complete_keeps_history() {
    let (mut s, c) = setup(at(2026, 12, 12, 17, 0));
    let mut sp = spec(Frequency::Daily);
    sp.due_time = Some("18:00".into());
    let t = s.create_task(new_task("a", Section::Daily, sp)).unwrap();
    let id = occs(&s, t.id)[0].id;
    // 17:00 + 1h is not later than the 18:00 deadline
    assert!(matches!(
        s.delay_occurrence(id, DelayChoice::OneHour, None),
        Err(CoreError::Invalid(_))
    ));
    c.set(at(2026, 12, 12, 17, 30));
    let o = s
        .delay_occurrence(id, DelayChoice::OneHour, Some(" stuck ".into()))
        .unwrap();
    assert_eq!(o.effective_deadline_utc, at(2026, 12, 12, 18, 30));
    assert_eq!(o.state, OccurrenceState::Delayed);
    c.set(at(2026, 12, 12, 17, 40));
    let o = s
        .delay_occurrence(id, DelayChoice::ThreeHours, None)
        .unwrap();
    assert_eq!(o.effective_deadline_utc, at(2026, 12, 12, 20, 40));
    assert_eq!(o.original_deadline_utc, at(2026, 12, 12, 18, 0));
    assert_eq!(o.delay_count, 2);
    c.set(at(2026, 12, 12, 19, 0));
    let o = s.complete_occurrence(id).unwrap();
    assert_eq!(o.state, OccurrenceState::Completed);
    assert!(!o.completed_late);
    assert_eq!(o.delay_count, 2);
    assert_eq!(count_events(&s, t.id, "delayed"), 2);
    assert_eq!(count_events(&s, t.id, "completed"), 1);
    let payload: String = s
        .conn
        .query_row(
            "SELECT payload FROM activity_events WHERE kind = 'delayed' ORDER BY id LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(v["from"], "2026-12-12T18:00:00Z");
    assert_eq!(v["to"], "2026-12-12T18:30:00Z");
    assert_eq!(v["choice"], "one_hour");
    assert_eq!(v["note"], "stuck");
    // cannot complete twice
    assert!(matches!(
        s.complete_occurrence(id),
        Err(CoreError::Conflict(_))
    ));
}

#[test]
fn completing_after_deadline_is_late() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    let mut sp = spec(Frequency::Daily);
    sp.due_time = Some("12:00".into());
    let t = s.create_task(new_task("a", Section::Daily, sp)).unwrap();
    let id = occs(&s, t.id)[0].id;
    c.set(at(2026, 12, 12, 13, 0));
    assert_eq!(
        s.get_occurrence(id).unwrap().state,
        OccurrenceState::Overdue
    );
    let o = s.complete_occurrence(id).unwrap();
    assert!(o.completed_late);
    let o = s.uncomplete_occurrence(id).unwrap();
    assert_eq!(o.outcome, Outcome::Pending);
    assert!(!o.completed_late);
    assert!(o.completed_utc.is_none());
    assert_eq!(count_events(&s, t.id, "uncompleted"), 1);
}

#[test]
fn completion_before_reset_counts_for_previous_day() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    set_settings(&mut s, |st| st.general.daily_reset_time = "07:00".into());
    let t = daily(&mut s, "a");
    let id = occs(&s, t.id)[0].id;
    c.set(at(2026, 12, 13, 3, 0));
    assert_eq!(s.reconcile().unwrap().created, 0);
    let o = s.complete_occurrence(id).unwrap();
    assert!(!o.completed_late);
    let cd: String = s
        .conn
        .query_row(
            "SELECT completed_day FROM occurrences WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(cd, "2026-12-12");
    c.set(at(2026, 12, 13, 7, 0));
    let r = s.reconcile().unwrap();
    assert_eq!((r.created, r.missed, r.day_changed), (1, 0, true));
}

#[test]
fn delay_into_next_period_keeps_both() {
    let (mut s, c) = setup(at(2026, 12, 12, 22, 0));
    let t = daily(&mut s, "a");
    let id = occs(&s, t.id)[0].id;
    let o = s.delay_occurrence(id, DelayChoice::Tomorrow, None).unwrap();
    assert_eq!(o.effective_deadline_utc, at(2026, 12, 14, 0, 0));
    assert_eq!(o.actionable_until_utc, at(2026, 12, 14, 0, 0));
    c.set(at(2026, 12, 13, 10, 0));
    let r = s.reconcile().unwrap();
    assert_eq!((r.created, r.missed), (1, 0));
    let w = s.widget_view().unwrap();
    let items = &w.sections[0].items;
    assert_eq!(items.len(), 2);
    let earlier: Vec<_> = items.iter().filter(|o| o.from_earlier_period).collect();
    assert_eq!(earlier.len(), 1);
    assert_eq!(earlier[0].id, id);
    assert_eq!(earlier[0].state, OccurrenceState::Delayed);
    assert_eq!((w.sections[0].completed, w.sections[0].total), (0, 1));
    // completing the carried item keeps it visible today
    s.complete_occurrence(id).unwrap();
    let w = s.widget_view().unwrap();
    assert_eq!(w.sections[0].items.len(), 2);
    // after its extended actionable time, an unresolved delayed one would be missed
    c.set(at(2026, 12, 14, 0, 0));
    let r = s.reconcile().unwrap();
    assert_eq!(r.missed, 1); // the 13th
    assert_eq!(s.get_occurrence(id).unwrap().outcome, Outcome::Completed);
}

#[test]
fn delay_next_week_and_custom_rules() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    let mut sp = spec(Frequency::Daily);
    sp.due_time = Some("18:00".into());
    let t = s.create_task(new_task("a", Section::Daily, sp)).unwrap();
    let id = occs(&s, t.id)[0].id;
    let o = s.delay_occurrence(id, DelayChoice::NextWeek, None).unwrap();
    assert_eq!(o.effective_deadline_utc, at(2026, 12, 19, 18, 0));
    assert_eq!(o.actionable_until_utc, at(2026, 12, 20, 0, 0));
    assert!(s
        .delay_occurrence(
            id,
            DelayChoice::Custom {
                until_utc: at(2026, 12, 12, 9, 0)
            },
            None
        )
        .is_err());
    assert!(s
        .delay_occurrence(
            id,
            DelayChoice::Custom {
                until_utc: at(2029, 1, 1, 0, 0)
            },
            None
        )
        .is_err());
    assert!(s
        .delay_occurrence(
            id,
            DelayChoice::Custom {
                until_utc: at(2026, 12, 15, 0, 0)
            },
            None
        )
        .is_err()); // earlier than current
    let o = s
        .delay_occurrence(
            id,
            DelayChoice::Custom {
                until_utc: at(2026, 12, 24, 12, 0),
            },
            None,
        )
        .unwrap();
    assert_eq!(o.effective_deadline_utc, at(2026, 12, 24, 12, 0));
    assert!(s
        .delay_occurrence(id, DelayChoice::Tomorrow, Some("x".repeat(501)))
        .is_err());
    // a week later the 12th is still pending (not missed) while new days are generated
    c.set(at(2026, 12, 19, 10, 0));
    s.reconcile().unwrap();
    assert_eq!(s.get_occurrence(id).unwrap().outcome, Outcome::Pending);
    assert_eq!(occs(&s, t.id).len(), 8);
}

#[test]
fn undo_delay_walks_back_the_stack() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    let mut sp = spec(Frequency::Daily);
    sp.due_time = Some("12:00".into());
    let t = s.create_task(new_task("a", Section::Daily, sp)).unwrap();
    let id = occs(&s, t.id)[0].id;
    assert!(matches!(s.undo_delay(id), Err(CoreError::Conflict(_))));
    c.set(at(2026, 12, 12, 11, 30));
    s.delay_occurrence(id, DelayChoice::OneHour, None).unwrap();
    s.delay_occurrence(id, DelayChoice::Tomorrow, None).unwrap();
    let o = s.get_occurrence(id).unwrap();
    assert_eq!(o.effective_deadline_utc, at(2026, 12, 13, 12, 0));
    assert_eq!(o.actionable_until_utc, at(2026, 12, 14, 0, 0));
    let o = s.undo_delay(id).unwrap();
    assert_eq!(o.effective_deadline_utc, at(2026, 12, 12, 12, 30));
    assert_eq!(o.actionable_until_utc, at(2026, 12, 13, 0, 0));
    assert_eq!(o.delay_count, 1);
    let o = s.undo_delay(id).unwrap();
    assert_eq!(o.effective_deadline_utc, at(2026, 12, 12, 12, 0));
    assert_eq!(o.delay_count, 0);
    assert_eq!(o.state, OccurrenceState::Pending);
    assert!(s.undo_delay(id).is_err());
    // delay again after undo: the new delay is the one undone next
    s.delay_occurrence(id, DelayChoice::ThreeHours, None)
        .unwrap();
    let o = s.undo_delay(id).unwrap();
    assert_eq!(o.effective_deadline_utc, at(2026, 12, 12, 12, 0));
    assert_eq!(count_events(&s, t.id, "delay_undone"), 3);
}

#[test]
fn skip_and_unskip() {
    let (mut s, _c) = setup(at(2026, 12, 12, 10, 0));
    let t = daily(&mut s, "a");
    let id = occs(&s, t.id)[0].id;
    assert!(s.skip_occurrence(id, Some("x".repeat(501))).is_err());
    let o = s.skip_occurrence(id, Some("  ill  ".into())).unwrap();
    assert_eq!(o.state, OccurrenceState::Skipped);
    assert_eq!(o.skip_reason.as_deref(), Some("ill"));
    assert!(o.skipped_utc.is_some());
    assert!(s.complete_occurrence(id).is_err());
    let w = s.widget_view().unwrap();
    assert_eq!((w.sections[0].completed, w.sections[0].total), (0, 0));
    assert_eq!(w.sections[0].items.len(), 1);
    let o = s.unskip_occurrence(id).unwrap();
    assert_eq!(o.outcome, Outcome::Pending);
    assert!(o.skip_reason.is_none() && o.skipped_utc.is_none());
    assert!(s.unskip_occurrence(id).is_err());
    assert_eq!(count_events(&s, t.id, "skipped"), 1);
    assert_eq!(count_events(&s, t.id, "unskipped"), 1);
}

#[test]
fn correct_history() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    let t = daily(&mut s, "a");
    let id = occs(&s, t.id)[0].id;
    c.set(at(2026, 12, 14, 10, 0));
    s.reconcile().unwrap();
    assert_eq!(s.get_occurrence(id).unwrap().outcome, Outcome::Missed);
    assert!(s.complete_occurrence(id).is_err());
    assert!(s.correct_occurrence(id, Outcome::Cancelled).is_err());
    let o = s.correct_occurrence(id, Outcome::Completed).unwrap();
    assert_eq!(o.outcome, Outcome::Completed);
    assert!(!o.completed_late);
    assert_eq!(
        o.completed_utc,
        Some(at(2026, 12, 12, 23, 59) + Duration::seconds(59))
    );
    // a corrected old occurrence does not reappear in today's widget
    assert!(s.widget_view().unwrap().sections[0]
        .items
        .iter()
        .all(|x| x.id != id));
    let o = s.correct_occurrence(id, Outcome::Skipped).unwrap();
    assert_eq!(o.outcome, Outcome::Skipped);
    assert!(o.completed_utc.is_none());
    s.correct_occurrence(id, Outcome::Missed).unwrap();
    assert_eq!(count_events(&s, t.id, "corrected"), 3);
    // same outcome: no-op
    s.correct_occurrence(id, Outcome::Missed).unwrap();
    assert_eq!(count_events(&s, t.id, "corrected"), 3);
    // reconcile never resurrects or re-misses it
    assert_eq!(s.reconcile().unwrap().missed, 0);
}

// ---------------------------------------------------------------- edge cases

#[test]
fn clock_moved_backwards() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    let t = daily(&mut s, "a");
    c.set(at(2026, 12, 16, 10, 0));
    s.reconcile().unwrap();
    let before = occs(&s, t.id);
    assert_eq!(before.len(), 5);
    c.set(at(2026, 12, 13, 10, 0));
    let r = s.reconcile().unwrap();
    assert_eq!((r.created, r.missed, r.day_changed), (0, 0, true));
    let after = occs(&s, t.id);
    assert_eq!(after.len(), 5);
    assert_eq!(
        after
            .iter()
            .filter(|o| o.outcome == Outcome::Missed)
            .count(),
        4
    );
    // widget does not show future-dated occurrences
    assert!(s.widget_view().unwrap().sections[0]
        .items
        .iter()
        .all(|o| o.scheduled_date <= day(2026, 12, 13)));
    c.set(at(2026, 12, 17, 10, 0));
    let r = s.reconcile().unwrap();
    assert_eq!((r.created, r.missed), (1, 1));
    assert_eq!(occs(&s, t.id).len(), 6);
}

#[test]
fn timezone_change_between_reconciles() {
    let (mut s, c) = setup(at(2026, 12, 12, 23, 30));
    let t = daily(&mut s, "a");
    s.reconcile().unwrap();
    // Fly to Auckland (UTC+13): it is already the 13th there.
    s.set_timezone_override(Some(chrono_tz::Pacific::Auckland));
    let r = s.reconcile().unwrap();
    assert_eq!((r.created, r.missed, r.day_changed), (1, 0, true));
    let o = occs(&s, t.id);
    assert_eq!(dates(&o), vec![day(2026, 12, 12), day(2026, 12, 13)]);
    assert_eq!(o[0].outcome, Outcome::Pending); // still actionable until London midnight
    let tz: String = s
        .conn
        .query_row(
            "SELECT timezone FROM occurrences WHERE id = ?1",
            [o[1].id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(tz, "Pacific/Auckland");
    assert_eq!(o[1].effective_deadline_utc, at(2026, 12, 13, 11, 0)); // midnight NZDT
                                                                      // Back to London: today is the 12th again; nothing duplicated.
    s.set_timezone_override(Some(London));
    c.set(at(2026, 12, 12, 23, 45));
    let r = s.reconcile().unwrap();
    assert_eq!((r.created, r.missed), (0, 0));
    assert_eq!(occs(&s, t.id).len(), 2);
}

#[test]
fn dst_week_generates_one_per_day() {
    let (mut s, c) = setup(at(2026, 3, 27, 12, 0));
    let t = daily(&mut s, "a");
    c.set(at(2026, 3, 31, 12, 0));
    s.reconcile().unwrap();
    let o = occs(&s, t.id);
    assert_eq!(
        dates(&o),
        vec![
            day(2026, 3, 27),
            day(2026, 3, 28),
            day(2026, 3, 29),
            day(2026, 3, 30),
            day(2026, 3, 31)
        ]
    );
    assert_eq!(o[2].effective_deadline_utc, at(2026, 3, 29, 23, 0));
    assert_eq!(o.iter().filter(|x| x.outcome == Outcome::Missed).count(), 4);
}

// ---------------------------------------------------------------- weekly / monthly via the store

#[test]
fn weekly_and_monthly_generation() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0)); // Saturday
    let w = s
        .create_task(new_task("w", Section::Weekly, spec(Frequency::Weekly)))
        .unwrap();
    let mut sp = spec(Frequency::Weekly);
    sp.weekdays = 1 | 4; // Mon, Wed
    let wd = s.create_task(new_task("wd", Section::Weekly, sp)).unwrap();
    let mut sp = spec(Frequency::Monthly);
    sp.month_day = Some(31);
    let m = s.create_task(new_task("m", Section::Monthly, sp)).unwrap();
    let mut sp = spec(Frequency::Monthly);
    sp.month_day = Some(5);
    let m5 = s.create_task(new_task("m5", Section::Monthly, sp)).unwrap();
    assert_eq!(dates(&occs(&s, w.id)), vec![day(2026, 12, 12)]);
    assert!(occs(&s, wd.id).is_empty()); // Mon/Wed of this week are before the start
    assert_eq!(dates(&occs(&s, m.id)), vec![day(2026, 12, 31)]);
    assert!(occs(&s, m5.id).is_empty());
    assert_eq!(s.next_scheduled_date(m5.id).unwrap(), Some(day(2027, 1, 5)));
    c.set(at(2026, 12, 14, 10, 0));
    s.reconcile().unwrap();
    assert_eq!(
        dates(&occs(&s, w.id)),
        vec![day(2026, 12, 12), day(2026, 12, 14)]
    );
    // both weekday occurrences of the new week exist from Monday
    assert_eq!(
        dates(&occs(&s, wd.id)),
        vec![day(2026, 12, 14), day(2026, 12, 16)]
    );
    c.set(at(2027, 2, 1, 10, 0));
    s.reconcile().unwrap();
    assert_eq!(
        dates(&occs(&s, m.id)),
        vec![day(2026, 12, 31), day(2027, 1, 31), day(2027, 2, 28)]
    );
    assert_eq!(
        dates(&occs(&s, m5.id)),
        vec![day(2027, 1, 5), day(2027, 2, 5)]
    );
    let view = s.widget_view().unwrap();
    let monthly = &view.sections[2];
    assert_eq!(
        (monthly.period_start, monthly.period_end),
        (day(2027, 2, 1), day(2027, 3, 1))
    );
    assert_eq!(monthly.items.len(), 2);
}

#[test]
fn once_task_is_generated_once() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    let mut sp = spec(Frequency::Once);
    sp.due_date = Some(day(2026, 12, 20));
    let t = s.create_task(new_task("o", Section::Daily, sp)).unwrap();
    let o = occs(&s, t.id);
    assert_eq!(o.len(), 1);
    assert_eq!(o[0].effective_deadline_utc, at(2026, 12, 21, 0, 0));
    assert_eq!(s.next_scheduled_date(t.id).unwrap(), None);
    c.set(at(2026, 12, 15, 10, 0));
    s.reconcile().unwrap();
    assert_eq!(occs(&s, t.id).len(), 1);
    assert_eq!(occs(&s, t.id)[0].outcome, Outcome::Pending);
    // visible in the widget as an earlier-period item until the due date
    assert!(s.widget_view().unwrap().sections[0]
        .items
        .iter()
        .any(|x| x.task_id == t.id && x.from_earlier_period));
}

// ---------------------------------------------------------------- widget

#[test]
fn widget_view_grouping_ordering_and_counts() {
    let (mut s, _c) = setup(at(2026, 12, 12, 10, 0));
    let a = daily(&mut s, "a");
    let b = daily(&mut s, "b");
    let c3 = daily(&mut s, "c");
    let w = s
        .create_task(new_task("w", Section::Weekly, spec(Frequency::Weekly)))
        .unwrap();
    s.complete_occurrence(occs(&s, a.id)[0].id).unwrap();
    s.skip_occurrence(occs(&s, c3.id)[0].id, None).unwrap();
    let v = s.widget_view().unwrap();
    assert_eq!(v.productivity_date, day(2026, 12, 12));
    let d = &v.sections[0];
    assert_eq!(d.section, Section::Daily);
    assert_eq!(
        d.items.iter().map(|o| o.task_id).collect::<Vec<_>>(),
        vec![a.id, b.id, c3.id]
    );
    assert_eq!((d.completed, d.total), (1, 2));
    assert_eq!(v.sections[1].items.len(), 1);
    assert_eq!(v.sections[1].items[0].task_id, w.id);
    assert_eq!(
        (v.sections[1].period_start, v.sections[1].period_end),
        (day(2026, 12, 7), day(2026, 12, 14))
    );
    assert!(v.sections[2].items.is_empty());
    let p = s.today_progress().unwrap();
    assert_eq!((p.completed, p.total), (1, 2));

    set_settings(&mut s, |st| {
        st.tasks.completed_ordering = CompletedOrdering::Bottom
    });
    let v = s.widget_view().unwrap();
    assert_eq!(
        v.sections[0]
            .items
            .iter()
            .map(|o| o.task_id)
            .collect::<Vec<_>>(),
        vec![b.id, a.id, c3.id]
    );

    // manual reorder
    s.reorder_tasks(Section::Daily, &[c3.id, b.id, a.id])
        .unwrap();
    set_settings(&mut s, |st| {
        st.tasks.completed_ordering = CompletedOrdering::InPlace
    });
    let v = s.widget_view().unwrap();
    assert_eq!(
        v.sections[0]
            .items
            .iter()
            .map(|o| o.task_id)
            .collect::<Vec<_>>(),
        vec![c3.id, b.id, a.id]
    );
    assert!(s.reorder_tasks(Section::Daily, &[w.id]).is_err());
    // failed reorder rolled back
    assert_eq!(s.get_task(c3.id).unwrap().display_order, 0);
}

// ---------------------------------------------------------------- misc task operations

#[test]
fn priority_duplicate_delete_and_list() {
    let (mut s, _c) = setup(at(2026, 12, 12, 10, 0));
    let cat = s.create_category("Home", None).unwrap();
    let mut nt = new_task("Laundry", Section::Daily, spec(Frequency::Daily));
    nt.category_id = Some(cat.id);
    nt.notes = "whites".into();
    let t = s.create_task(nt).unwrap();
    assert_eq!(t.category_name.as_deref(), Some("Home"));
    s.set_priority(t.id, Priority::Urgent).unwrap();
    assert_eq!(s.get_task(t.id).unwrap().priority, Priority::Urgent);
    assert_eq!(count_events(&s, t.id, "priority_changed"), 1);
    let d = s.duplicate_task(t.id).unwrap();
    assert_ne!(d.uuid, t.uuid);
    assert_eq!(d.title, "Laundry");
    assert_eq!(d.display_order, t.display_order + 1);
    assert_eq!(occs(&s, d.id).len(), 1);
    let found = s
        .list_tasks(&TaskListQuery {
            text: Some("whit".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(found.len(), 2);
    let found = s
        .list_tasks(&TaskListQuery {
            text: Some("100%".into()),
            ..Default::default()
        })
        .unwrap();
    assert!(found.is_empty());
    s.delete_task(t.id).unwrap();
    assert!(matches!(s.get_task(t.id), Err(CoreError::NotFound(_))));
    assert!(s.delete_task(t.id).is_err());
    let left: i64 = s
        .conn
        .query_row("SELECT COUNT(*) FROM occurrences", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 1);
    let ev: i64 = s
        .conn
        .query_row(
            "SELECT COUNT(*) FROM activity_events WHERE task_id = ?1",
            [t.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ev, 0);
    // ThisAndFuture: clear category, notes
    let mut u = update(d.id, EditScope::ThisAndFuture);
    u.clear_category = true;
    u.notes = Some("colours".into());
    let d2 = s.update_task(u).unwrap();
    assert_eq!(d2.category_id, None);
    assert_eq!(d2.notes, "colours");
}

#[test]
fn mutations_mark_data_changed() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    assert!(s.meta_get("last_data_change_utc").unwrap().is_none());
    let t = daily(&mut s, "a");
    assert_eq!(
        s.meta_get("last_data_change_utc").unwrap().as_deref(),
        Some("2026-12-12T10:00:00Z")
    );
    c.set(at(2026, 12, 12, 11, 0));
    s.complete_occurrence(occs(&s, t.id)[0].id).unwrap();
    assert_eq!(
        s.meta_get("last_data_change_utc").unwrap().as_deref(),
        Some("2026-12-12T11:00:00Z")
    );
}

// ---------------------------------------------------------------- wakeups & notifications

#[test]
fn next_wakeup_is_next_boundary() {
    let (mut s, c) = setup(at(2026, 12, 12, 10, 0));
    assert_eq!(s.next_wakeup().unwrap(), Some(at(2026, 12, 13, 0, 0)));
    set_settings(&mut s, |st| st.general.daily_reset_time = "04:00".into());
    assert_eq!(s.next_wakeup().unwrap(), Some(at(2026, 12, 13, 4, 0)));
    let mut sp = spec(Frequency::Daily);
    sp.due_time = Some("18:00".into());
    sp.reminder_time = Some("16:00".into());
    s.create_task(new_task("a", Section::Daily, sp)).unwrap();
    assert_eq!(s.next_wakeup().unwrap(), Some(at(2026, 12, 12, 18, 0)));
    set_settings(&mut s, |st| {
        st.notifications.enabled = true;
    });
    assert_eq!(s.next_wakeup().unwrap(), Some(at(2026, 12, 12, 16, 0)));
    c.set(at(2026, 12, 12, 16, 30));
    assert_eq!(s.next_wakeup().unwrap(), Some(at(2026, 12, 12, 17, 45))); // deadline lead 15 min
    c.set(at(2026, 12, 12, 17, 50));
    assert_eq!(s.next_wakeup().unwrap(), Some(at(2026, 12, 12, 18, 0)));
    c.set(at(2026, 12, 12, 18, 0));
    assert_eq!(s.next_wakeup().unwrap(), Some(at(2026, 12, 13, 4, 0)));
    set_settings(&mut s, |st| {
        st.notifications.daily_summary = true;
        st.notifications.daily_summary_time = "08:00".into();
    });
    assert_eq!(s.next_wakeup().unwrap(), Some(at(2026, 12, 13, 4, 0)));
    c.set(at(2026, 12, 13, 5, 0));
    s.reconcile().unwrap();
    assert_eq!(s.next_wakeup().unwrap(), Some(at(2026, 12, 13, 8, 0)));
}

#[test]
fn notifications_dedup_and_quiet_hours() {
    let (mut s, c) = setup(at(2026, 12, 12, 9, 0));
    let mut sp = spec(Frequency::Daily);
    sp.reminder_time = Some("10:00".into());
    sp.due_time = Some("23:30".into());
    let t = s
        .create_task(new_task("Call mum", Section::Daily, sp))
        .unwrap();
    let mut nt = new_task("Secret", Section::Daily, spec(Frequency::Daily));
    nt.notes = "private notes".into();
    s.create_task(nt).unwrap();
    c.set(at(2026, 12, 12, 10, 5));
    assert!(s.due_notifications().unwrap().is_empty()); // disabled by default
    set_settings(&mut s, |st| {
        st.notifications.enabled = true;
        st.notifications.overdue_reminders = true;
        st.notifications.quiet_hours = true;
        st.notifications.quiet_start = "22:00".into();
        st.notifications.quiet_end = "07:00".into();
    });
    let n = s.due_notifications().unwrap();
    assert_eq!(n.len(), 1);
    assert_eq!(n[0].kind, "reminder");
    assert_eq!(n[0].title, "Call mum");
    assert!(!n[0].body.contains("private"));
    let occ_uuid = occs(&s, t.id)[0].uuid.clone();
    assert_eq!(n[0].target_key, occ_uuid);
    assert!(s.record_notification(&n[0]).unwrap());
    assert!(!s.record_notification(&n[0]).unwrap());
    assert!(s.due_notifications().unwrap().is_empty());

    // deadline reminder falls inside quiet hours (22:00-07:00, wrapping midnight)
    c.set(at(2026, 12, 12, 23, 20));
    assert!(s.due_notifications().unwrap().is_empty());
    // something is waiting: wake at the end of quiet hours
    assert_eq!(s.next_wakeup().unwrap(), Some(at(2026, 12, 12, 23, 30)));
    set_settings(&mut s, |st| st.notifications.quiet_hours = false);
    let n = s.due_notifications().unwrap();
    assert_eq!(n.len(), 1);
    assert_eq!(n[0].kind, "deadline");
    assert_eq!(n[0].target_key, format!("{occ_uuid}:2026-12-12T23:30:00Z"));
    assert_eq!(n[0].body, "Due at 23:30");
    s.record_notification(&n[0]).unwrap();
    assert!(s.due_notifications().unwrap().is_empty());
    // a delay produces a new deadline key, so it can notify once more
    let o = s
        .delay_occurrence(
            occs(&s, t.id)[0].id,
            DelayChoice::Custom {
                until_utc: at(2026, 12, 12, 23, 34),
            },
            None,
        )
        .unwrap();
    assert_eq!(o.effective_deadline_utc, at(2026, 12, 12, 23, 34));
    let n = s.due_notifications().unwrap();
    assert_eq!(n.len(), 1);
    assert_eq!(n[0].kind, "deadline");
    s.record_notification(&n[0]).unwrap();
    // overdue once
    c.set(at(2026, 12, 12, 23, 35));
    let n = s.due_notifications().unwrap();
    assert_eq!(
        n.iter().map(|x| x.kind).collect::<Vec<_>>(),
        vec!["overdue"]
    );
    s.record_notification(&n[0]).unwrap();
    assert!(s.due_notifications().unwrap().is_empty());
    // delayed and overdue again: alerts again
    s.delay_occurrence(o.id, DelayChoice::OneHour, None)
        .unwrap();
    c.set(at(2026, 12, 13, 0, 40));
    let n = s.due_notifications().unwrap();
    assert!(n
        .iter()
        .any(|x| x.kind == "overdue" && x.occurrence_id == Some(o.id)));
}

#[test]
fn quiet_hours_window_edges() {
    let (mut s, c) = setup(at(2026, 12, 12, 21, 59));
    set_settings(&mut s, |st| {
        st.notifications.enabled = true;
        st.notifications.quiet_hours = true;
        st.notifications.quiet_start = "22:00".into();
        st.notifications.quiet_end = "07:00".into();
    });
    let env = s.env();
    assert_eq!(s.quiet_hours_end(&env), None);
    c.set(at(2026, 12, 12, 22, 0));
    assert_eq!(s.quiet_hours_end(&s.env()), Some(at(2026, 12, 13, 7, 0)));
    c.set(at(2026, 12, 13, 6, 59));
    assert_eq!(s.quiet_hours_end(&s.env()), Some(at(2026, 12, 13, 7, 0)));
    c.set(at(2026, 12, 13, 7, 0));
    assert_eq!(s.quiet_hours_end(&s.env()), None);
    // non-wrapping window
    set_settings(&mut s, |st| {
        st.notifications.quiet_start = "12:00".into();
        st.notifications.quiet_end = "14:00".into();
    });
    c.set(at(2026, 12, 13, 13, 0));
    assert_eq!(s.quiet_hours_end(&s.env()), Some(at(2026, 12, 13, 14, 0)));
    c.set(at(2026, 12, 13, 14, 0));
    assert_eq!(s.quiet_hours_end(&s.env()), None);
}

#[test]
fn daily_summary_once_per_day() {
    let (mut s, c) = setup(at(2026, 12, 12, 7, 0));
    set_settings(&mut s, |st| {
        st.notifications.enabled = true;
        st.notifications.daily_summary = true;
        st.notifications.daily_summary_time = "08:00".into();
    });
    daily(&mut s, "a");
    let mut sp = spec(Frequency::Daily);
    sp.due_time = Some("07:30".into());
    s.create_task(new_task("b", Section::Daily, sp)).unwrap();
    assert!(s
        .due_notifications()
        .unwrap()
        .iter()
        .all(|n| n.kind != "daily_summary"));
    c.set(at(2026, 12, 12, 8, 0));
    let n: Vec<_> = s
        .due_notifications()
        .unwrap()
        .into_iter()
        .filter(|n| n.kind == "daily_summary")
        .collect();
    assert_eq!(n.len(), 1);
    assert_eq!(n[0].target_key, "2026-12-12");
    assert_eq!(n[0].body, "1 task today, 1 overdue");
    assert!(s.record_notification(&n[0]).unwrap());
    assert!(s
        .due_notifications()
        .unwrap()
        .iter()
        .all(|n| n.kind != "daily_summary"));
}

#[test]
fn unreadable_settings_are_kept_aside() {
    let (mut s, _c) = setup(at(2026, 12, 12, 10, 0));
    s.conn
        .execute(
            "INSERT OR REPLACE INTO settings(key, value) VALUES('app', '{broken')",
            [],
        )
        .unwrap();
    s.reload().unwrap();
    assert_eq!(
        s.meta_get("settings_unreadable").unwrap().as_deref(),
        Some("{broken")
    );
}
