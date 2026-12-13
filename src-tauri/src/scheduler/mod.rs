//! Event-driven scheduler: one background thread, no polling.
//!
//! Each pass: lock store -> `reconcile()` -> collect due notifications (recording each one
//! *before* showing it, so a notification is delivered at most once even if the app crashes
//! between the two steps) -> `auto_backup_if_needed()` -> `next_wakeup()` -> unlock. Then
//! notifications are shown and a change is broadcast if reconcile created or closed
//! occurrences or the productivity day rolled over.
//!
//! The thread then sleeps on a condvar until `min(next_wakeup, now + 5 min)` or until woken
//! (mutations, settings changes, window focus/visibility). The 5-minute cap exists only to
//! notice system sleep/resume and wall-clock changes: `Condvar::wait_timeout` measures a
//! monotonic duration, which does not advance while the machine is suspended and does not
//! follow manual clock or timezone changes, so a single long wait could overshoot a day
//! boundary by the length of the suspend. A cheap pass every 5 minutes bounds that error.
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use chrono::{DateTime, Utc};
use slate_core::engine::PendingNotification;
use tauri::{AppHandle, Manager};

use crate::events::{self, SCOPE_DAY, SCOPE_OCCURRENCES};
use crate::state::{lock, AppState};

/// Upper bound for one wait; see module docs.
pub const MAX_WAIT: Duration = Duration::from_secs(5 * 60);
/// Lower bound so a misbehaving `next_wakeup` (e.g. an instant in the past) cannot spin.
pub const MIN_WAIT: Duration = Duration::from_secs(1);
/// Wake slightly after a boundary so `now >= boundary` holds when reconciling.
pub const BOUNDARY_SLACK: Duration = Duration::from_millis(250);

#[derive(Default)]
struct Signal {
    wake: bool,
    stop: bool,
}

#[derive(Clone, Default)]
pub struct Scheduler {
    inner: Arc<(Mutex<Signal>, Condvar)>,
    thread: Arc<Mutex<Option<JoinHandle<()>>>>,
}

impl Scheduler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Request an immediate pass (cheap; coalesces).
    pub fn wake(&self) {
        let (m, cv) = &*self.inner;
        lock(m).wake = true;
        cv.notify_one();
    }

    pub fn stop(&self) {
        let (m, cv) = &*self.inner;
        lock(m).stop = true;
        cv.notify_one();
    }

    pub fn start(&self, app: AppHandle) {
        let inner = self.inner.clone();
        let spawned = std::thread::Builder::new()
            .name("slate-scheduler".into())
            .spawn(move || run(app, inner));
        match spawned {
            Ok(h) => *lock(&self.thread) = Some(h),
            Err(e) => log::error!("could not start scheduler thread: {e}"),
        }
    }
}

/// How long to sleep given the next interesting instant. Pure for testing.
pub fn compute_wait(now: DateTime<Utc>, next: Option<DateTime<Utc>>) -> Duration {
    let Some(next) = next else { return MAX_WAIT };
    match (next - now).to_std() {
        Ok(d) => (d + BOUNDARY_SLACK).clamp(MIN_WAIT, MAX_WAIT),
        Err(_) => MIN_WAIT, // already in the past
    }
}

fn run(app: AppHandle, inner: Arc<(Mutex<Signal>, Condvar)>) {
    log::info!("scheduler started");
    loop {
        let next = pass(&app);
        let wait = compute_wait(Utc::now(), next);
        let (m, cv) = &*inner;
        let mut sig = lock(m);
        if !sig.wake && !sig.stop {
            sig = match cv.wait_timeout_while(sig, wait, |s| !s.wake && !s.stop) {
                Ok((g, _)) => g,
                Err(p) => p.into_inner().0,
            };
        }
        if sig.stop {
            break;
        }
        sig.wake = false;
    }
    log::info!("scheduler stopped");
}

struct PassResult {
    created: u32,
    missed: u32,
    day_changed: bool,
    to_show: Vec<PendingNotification>,
    next: Option<DateTime<Utc>>,
}

fn pass(app: &AppHandle) -> Option<DateTime<Utc>> {
    let state = app.state::<AppState>();
    let backup_dir = state.paths.backup_dir.clone();
    let result = state.with_store(|store| {
        let mut r = PassResult {
            created: 0,
            missed: 0,
            day_changed: false,
            to_show: Vec::new(),
            next: None,
        };
        match store.reconcile() {
            Ok(rep) => {
                r.created = rep.created;
                r.missed = rep.missed;
                r.day_changed = rep.day_changed;
            }
            Err(e) => log::warn!("reconcile failed: {}", e.code()),
        }
        match store.due_notifications() {
            Ok(list) => {
                for n in list {
                    match store.record_notification(&n) {
                        Ok(true) => r.to_show.push(n),
                        Ok(false) => {}
                        Err(e) => {
                            log::warn!("could not record {} notification: {}", n.kind, e.code())
                        }
                    }
                }
            }
            Err(e) => log::warn!("notification planning failed: {}", e.code()),
        }
        if store.settings().data.auto_backup {
            match store.auto_backup_if_needed(&backup_dir) {
                Ok(Some(_)) => log::info!("automatic backup written"),
                Ok(None) => {}
                Err(e) => log::warn!("automatic backup failed: {}", e.code()),
            }
        }
        match store.next_wakeup() {
            Ok(n) => r.next = n,
            Err(e) => log::warn!("next_wakeup failed: {}", e.code()),
        }
        r
    });
    let r = result?; // recovery mode: nothing to schedule
    crate::notifications::deliver(app, &r.to_show);
    if r.day_changed {
        log::info!("productivity day changed");
        events::emit_change(app, &[SCOPE_DAY, SCOPE_OCCURRENCES]);
    } else if r.created > 0 || r.missed > 0 {
        log::debug!("reconcile: {} created, {} closed", r.created, r.missed);
        events::emit_change(app, &[SCOPE_OCCURRENCES]);
    }
    r.next
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn t(h: u32, m: u32, s: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 3, 29, h, m, s).unwrap()
    }

    #[test]
    fn no_next_event_waits_the_cap() {
        assert_eq!(compute_wait(t(10, 0, 0), None), MAX_WAIT);
    }

    #[test]
    fn far_event_is_capped() {
        assert_eq!(compute_wait(t(10, 0, 0), Some(t(23, 0, 0))), MAX_WAIT);
    }

    #[test]
    fn near_event_waits_until_just_after_it() {
        assert_eq!(
            compute_wait(t(10, 0, 0), Some(t(10, 2, 0))),
            Duration::from_secs(120) + BOUNDARY_SLACK
        );
    }

    #[test]
    fn past_or_immediate_event_never_spins() {
        assert_eq!(compute_wait(t(10, 0, 0), Some(t(9, 0, 0))), MIN_WAIT);
        assert_eq!(compute_wait(t(10, 0, 0), Some(t(10, 0, 0))), MIN_WAIT);
    }
}
