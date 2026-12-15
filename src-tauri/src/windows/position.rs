//! Window geometry: validation of saved positions against the current monitors, default
//! placement, and debounced persistence.
//!
//! Positions are stored in physical pixels together with the monitor name and scale factor.
//! On restore the saved rectangle must still be reachable on a connected monitor (enough of
//! the top edge visible to grab and drag); otherwise the default placement is used, which
//! handles a removed monitor or a changed layout.
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use slate_core::WindowPosition;
use tauri::{AppHandle, Manager, Monitor, WebviewWindow};

use crate::state::{lock, AppState};

/// Debounce delay for Moved/Resized bursts while dragging.
pub const SAVE_DEBOUNCE: Duration = Duration::from_millis(600);
/// Logical margin between the widget and the work-area edge in default placement.
pub const DEFAULT_MARGIN: f64 = 24.0;
/// Logical width of the top edge that must stay visible for a saved position to be used.
const MIN_VISIBLE_W: f64 = 64.0;
/// Logical height of the top strip (drag handle) that must be on-screen.
const MIN_VISIBLE_H: f64 = 32.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    fn right(&self) -> i64 {
        self.x as i64 + self.w as i64
    }
    fn bottom(&self) -> i64 {
        self.y as i64 + self.h as i64
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonitorArea {
    pub name: Option<String>,
    pub bounds: Rect,
    pub work: Rect,
    pub scale: f64,
}

impl MonitorArea {
    pub fn from_monitor(m: &Monitor) -> Self {
        let p = m.position();
        let s = m.size();
        let wa = m.work_area();
        let bounds = Rect {
            x: p.x,
            y: p.y,
            w: s.width,
            h: s.height,
        };
        let work = Rect {
            x: wa.position.x,
            y: wa.position.y,
            w: wa.size.width,
            h: wa.size.height,
        };
        // Some X11/Wayland setups report an empty work area; fall back to the full bounds.
        let work = if work.w == 0 || work.h == 0 {
            bounds
        } else {
            work
        };
        Self {
            name: m.name().cloned(),
            bounds,
            work,
            scale: sane_scale(m.scale_factor()),
        }
    }

    fn contains_point(&self, x: f64, y: f64) -> bool {
        let b = self.bounds;
        x >= b.x as f64 && x < b.right() as f64 && y >= b.y as f64 && y < b.bottom() as f64
    }
}

fn sane_scale(s: f64) -> f64 {
    if s.is_finite() && s > 0.1 && s < 10.0 {
        s
    } else {
        1.0
    }
}

fn px(logical: f64, scale: f64) -> u32 {
    (logical * scale).round().max(1.0) as u32
}

/// Is the saved rectangle still usable on `m`? Requires a strip of the top edge (where the
/// drag handle is) to lie inside the monitor's bounds.
fn reachable_on(r: &Rect, m: &MonitorArea) -> bool {
    let b = m.bounds;
    let overlap_w = r.right().min(b.right()) - (r.x as i64).max(b.x as i64);
    let need_w = (MIN_VISIBLE_W * m.scale).min(r.w as f64) as i64;
    let top_ok =
        r.y as i64 >= b.y as i64 && (r.y as i64) + (MIN_VISIBLE_H * m.scale) as i64 <= b.bottom();
    overlap_w >= need_w.max(1) && top_ok
}

/// Validate a saved position. Returns the rectangle to use, or None for default placement.
/// `min_logical` is the window's minimum inner size; `keep_size == false` drops the saved size.
pub fn validate_saved(
    saved: &WindowPosition,
    monitors: &[MonitorArea],
    min_logical: (f64, f64),
    default_logical: (f64, f64),
    keep_size: bool,
) -> Option<Rect> {
    let saved_scale = sane_scale(saved.scale_factor);
    let mut r = Rect {
        x: saved.x,
        y: saved.y,
        w: saved.width.max(1),
        h: saved.height.max(1),
    };
    let m = monitors.iter().find(|m| reachable_on(&r, m))?;
    // DPI of that monitor changed since saving (e.g. scaling setting changed): keep the same
    // logical size.
    let same_monitor = saved.monitor_name.is_some() && saved.monitor_name == m.name;
    if same_monitor && (m.scale - saved_scale).abs() > 0.01 {
        r.w = (r.w as f64 * m.scale / saved_scale).round() as u32;
        r.h = (r.h as f64 * m.scale / saved_scale).round() as u32;
    }
    if !keep_size {
        r.w = px(default_logical.0, m.scale);
        r.h = px(default_logical.1, m.scale);
    }
    let (min_w, min_h) = (px(min_logical.0, m.scale), px(min_logical.1, m.scale));
    r.w = r.w.max(min_w).min(m.work.w.max(min_w));
    r.h = r.h.max(min_h).min(m.work.h.max(min_h));
    Some(r)
}

/// Default widget placement: top-right corner of the work area with a margin.
pub fn default_widget_rect(m: &MonitorArea, size_logical: (f64, f64)) -> Rect {
    let w = px(size_logical.0, m.scale).min(m.work.w);
    let h = px(size_logical.1, m.scale).min(m.work.h);
    let margin = (DEFAULT_MARGIN * m.scale).round() as i64;
    let x = (m.work.right() - w as i64 - margin).max(m.work.x as i64);
    let y = (m.work.y as i64 + margin)
        .min(m.work.bottom() - h as i64)
        .max(m.work.y as i64);
    Rect {
        x: x as i32,
        y: y as i32,
        w,
        h,
    }
}

/// Place a new window of `size_logical` offset by `step_logical` (down and right) from
/// `anchor` (an existing window's top-left, physical pixels), stepping further while the spot
/// is already taken by one of `occupied` (other windows' top-left corners), and clamped into
/// the monitor's work area.
pub fn cascade_rect(
    m: &MonitorArea,
    anchor: (i32, i32),
    size_logical: (f64, f64),
    step_logical: f64,
    occupied: &[(i32, i32)],
) -> Rect {
    let w = px(size_logical.0, m.scale).min(m.work.w);
    let h = px(size_logical.1, m.scale).min(m.work.h);
    let step = (step_logical * m.scale).round() as i64;
    let clamp = |x: i64, y: i64| {
        let x = x.min(m.work.right() - w as i64).max(m.work.x as i64);
        let y = y.min(m.work.bottom() - h as i64).max(m.work.y as i64);
        (x, y)
    };
    let (mut x, mut y) = clamp(anchor.0 as i64 + step, anchor.1 as i64 + step);
    for i in 0..20 {
        if !occupied
            .iter()
            .any(|&(ox, oy)| ox as i64 == x && oy as i64 == y)
        {
            break;
        }
        // Wrapped against the work-area edge: restart the cascade from its top-left corner.
        let (nx, ny) = clamp(x + step, y + step);
        (x, y) = if (nx, ny) == (x, y) {
            clamp(m.work.x as i64 + step * i, m.work.y as i64 + step * i)
        } else {
            (nx, ny)
        };
    }
    Rect {
        x: x as i32,
        y: y as i32,
        w,
        h,
    }
}

/// Centre a window of the given logical size in the work area.
pub fn centered_rect(m: &MonitorArea, size_logical: (f64, f64)) -> Rect {
    let w = px(size_logical.0, m.scale).min(m.work.w);
    let h = px(size_logical.1, m.scale).min(m.work.h);
    let x = m.work.x as i64 + (m.work.w as i64 - w as i64) / 2;
    let y = m.work.y as i64 + (m.work.h as i64 - h as i64) / 2;
    Rect {
        x: x as i32,
        y: y as i32,
        w,
        h,
    }
}

/// A window sized to `frac` of the work area, clamped to `[min, max]` logical pixels (and
/// never larger than the work area), centred in it. Used for the dashboard's first opening so
/// it suits both a small laptop and a large monitor.
pub fn fitted_rect(m: &MonitorArea, frac: f64, min: (f64, f64), max: (f64, f64)) -> Rect {
    let fit = |work: u32, lo: f64, hi: f64| {
        let v = (work as f64 * frac).clamp(lo * m.scale, (hi * m.scale).max(lo * m.scale));
        (v.round() as u32).clamp(1, work.max(1))
    };
    let w = fit(m.work.w, min.0, max.0);
    let h = fit(m.work.h, min.1, max.1);
    Rect {
        x: m.work.x + ((m.work.w - w) / 2) as i32,
        y: m.work.y + ((m.work.h - h) / 2) as i32,
        w,
        h,
    }
}

pub fn monitor_at(monitors: &[MonitorArea], x: f64, y: f64) -> Option<&MonitorArea> {
    monitors.iter().find(|m| m.contains_point(x, y))
}

pub fn current_monitors(app: &AppHandle) -> Vec<MonitorArea> {
    match app.available_monitors() {
        Ok(list) => list.iter().map(MonitorArea::from_monitor).collect(),
        Err(e) => {
            log::warn!("cannot enumerate monitors: {e}");
            Vec::new()
        }
    }
}

pub fn primary_monitor(app: &AppHandle, monitors: &[MonitorArea]) -> Option<MonitorArea> {
    match app.primary_monitor() {
        Ok(Some(m)) => Some(MonitorArea::from_monitor(&m)),
        _ => monitors.first().cloned(),
    }
}

/// Monitor under the mouse cursor (falls back to the primary monitor, e.g. on Wayland where
/// the global cursor position is not available).
pub fn cursor_monitor(app: &AppHandle) -> Option<MonitorArea> {
    let monitors = current_monitors(app);
    if let Ok(p) = app.cursor_position() {
        if let Some(m) = monitor_at(&monitors, p.x, p.y) {
            return Some(m.clone());
        }
    }
    primary_monitor(app, &monitors)
}

pub fn apply_rect(window: &WebviewWindow, r: Rect) {
    if let Err(e) = window.set_size(tauri::PhysicalSize::new(r.w, r.h)) {
        log::warn!("set_size failed: {e}");
    }
    if let Err(e) = window.set_position(tauri::PhysicalPosition::new(r.x, r.y)) {
        log::warn!("set_position failed: {e}");
    }
}

// ------------------------------------------------------------------ debounced saving

#[derive(Default)]
struct Pending {
    due: HashMap<String, Instant>,
    stop: bool,
}

/// One background thread; sleeps indefinitely while nothing is pending, otherwise until the
/// earliest deadline. Each Moved/Resized event just pushes that window's deadline back.
#[derive(Clone, Default)]
pub struct PositionSaver {
    inner: Arc<(Mutex<Pending>, Condvar)>,
}

impl PositionSaver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn schedule(&self, label: &str) {
        let (m, cv) = &*self.inner;
        lock(m)
            .due
            .insert(label.to_string(), Instant::now() + SAVE_DEBOUNCE);
        cv.notify_one();
    }

    /// Save every pending window now (before exit / on close).
    pub fn flush(&self, app: &AppHandle) {
        let labels: Vec<String> = lock(&self.inner.0).due.drain().map(|(k, _)| k).collect();
        for l in labels {
            save_now(app, &l);
        }
    }

    /// Capture one window's geometry now (it is about to close) and drop its pending timer.
    /// The database write happens off the calling thread, which may be the UI thread.
    pub fn flush_one(&self, app: &AppHandle, label: &str) {
        let was_pending = lock(&self.inner.0).due.remove(label).is_some();
        if !was_pending {
            return;
        }
        if let Some(p) = capture(app, label) {
            let app = app.clone();
            let label = label.to_string();
            tauri::async_runtime::spawn_blocking(move || persist(&app, &label, &p));
        }
    }

    pub fn stop(&self) {
        let (m, cv) = &*self.inner;
        lock(m).stop = true;
        cv.notify_one();
    }

    pub fn start(&self, app: AppHandle) {
        let inner = self.inner.clone();
        let spawned = std::thread::Builder::new()
            .name("slate-positions".into())
            .spawn(move || loop {
                let (m, cv) = &*inner;
                let mut g = lock(m);
                loop {
                    if g.stop {
                        return;
                    }
                    let now = Instant::now();
                    match g.due.values().min().copied() {
                        None => g = cv.wait(g).unwrap_or_else(|p| p.into_inner()),
                        Some(t) if t > now => {
                            g = cv
                                .wait_timeout(g, t - now)
                                .map(|r| r.0)
                                .unwrap_or_else(|p| p.into_inner().0)
                        }
                        Some(_) => break,
                    }
                }
                let now = Instant::now();
                let ready: Vec<String> = g
                    .due
                    .iter()
                    .filter(|(_, t)| **t <= now)
                    .map(|(k, _)| k.clone())
                    .collect();
                for k in &ready {
                    g.due.remove(k);
                }
                drop(g);
                for label in ready {
                    save_now(&app, &label);
                }
            });
        if let Err(e) = spawned {
            log::error!("could not start position saver: {e}");
        }
    }
}

/// Read the window geometry (no locks held) and persist it.
fn save_now(app: &AppHandle, label: &str) {
    if let Some(p) = capture(app, label) {
        persist(app, label, &p);
    }
}

/// Current geometry, or None when it should not be saved (minimised, maximised, hidden,
/// recovery mode, native Wayland).
fn capture(app: &AppHandle, label: &str) -> Option<WindowPosition> {
    let w = app.get_webview_window(label)?;
    let skip = w.is_minimized().unwrap_or(true)
        || w.is_maximized().unwrap_or(false)
        || !w.is_visible().unwrap_or(false);
    if skip {
        return None;
    }
    let state = app.state::<AppState>();
    if state.session.native_wayland() {
        // Wayland does not expose global window positions; saving a bogus (0,0) origin would
        // defeat default placement elsewhere.
        return None;
    }
    let (Ok(pos), Ok(size)) = (w.outer_position(), w.inner_size()) else {
        return None;
    };
    let monitor = w.current_monitor().ok().flatten();
    Some(WindowPosition {
        x: pos.x,
        y: pos.y,
        width: size.width,
        height: size.height,
        monitor_name: monitor.and_then(|m| m.name().cloned()),
        scale_factor: w.scale_factor().unwrap_or(1.0),
    })
}

fn persist(app: &AppHandle, label: &str, p: &WindowPosition) {
    let state = app.state::<AppState>();
    if !state.has_store() {
        return; // recovery mode: nothing to save into
    }
    if let Err(e) = state.read(|s| s.save_window_position(label, p)) {
        log::warn!("could not save {label} position: {}", e.code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(name: &str, x: i32, y: i32, w: u32, h: u32, scale: f64) -> MonitorArea {
        let bounds = Rect { x, y, w, h };
        MonitorArea {
            name: Some(name.into()),
            bounds,
            work: Rect { x, y, w, h: h - 48 },
            scale,
        }
    }

    fn saved(x: i32, y: i32, w: u32, h: u32, name: &str, scale: f64) -> WindowPosition {
        WindowPosition {
            x,
            y,
            width: w,
            height: h,
            monitor_name: Some(name.into()),
            scale_factor: scale,
        }
    }

    const MIN: (f64, f64) = (260.0, 200.0);
    const DEF: (f64, f64) = (340.0, 480.0);

    #[test]
    fn keeps_position_on_existing_monitor() {
        let ms = [mon("A", 0, 0, 1920, 1080, 1.0)];
        let r = validate_saved(&saved(100, 100, 340, 480, "A", 1.0), &ms, MIN, DEF, true).unwrap();
        assert_eq!(
            r,
            Rect {
                x: 100,
                y: 100,
                w: 340,
                h: 480
            }
        );
    }

    #[test]
    fn rejects_position_on_removed_monitor() {
        let ms = [mon("A", 0, 0, 1920, 1080, 1.0)];
        assert!(
            validate_saved(&saved(2500, 100, 340, 480, "B", 1.0), &ms, MIN, DEF, true).is_none()
        );
        // Title strip above the top of the screen is unreachable too.
        assert!(
            validate_saved(&saved(100, -400, 340, 480, "A", 1.0), &ms, MIN, DEF, true).is_none()
        );
    }

    #[test]
    fn accepts_secondary_monitor_with_negative_coordinates() {
        let ms = [
            mon("A", 0, 0, 1920, 1080, 1.0),
            mon("B", -2560, 0, 2560, 1440, 1.0),
        ];
        let r = validate_saved(&saved(-800, 200, 340, 480, "B", 1.0), &ms, MIN, DEF, true).unwrap();
        assert_eq!(r.x, -800);
    }

    #[test]
    fn mostly_offscreen_but_grabbable_is_kept() {
        let ms = [mon("A", 0, 0, 1920, 1080, 1.0)];
        assert!(
            validate_saved(&saved(1800, 100, 340, 480, "A", 1.0), &ms, MIN, DEF, true).is_some()
        );
        assert!(
            validate_saved(&saved(1900, 100, 340, 480, "A", 1.0), &ms, MIN, DEF, true).is_none()
        );
    }

    #[test]
    fn rescales_size_when_monitor_dpi_changed() {
        let ms = [mon("A", 0, 0, 3840, 2160, 2.0)];
        let r = validate_saved(&saved(100, 100, 340, 480, "A", 1.0), &ms, MIN, DEF, true).unwrap();
        assert_eq!((r.w, r.h), (680, 960));
    }

    #[test]
    fn enforces_minimum_and_work_area_size() {
        let ms = [mon("A", 0, 0, 1280, 720, 1.0)];
        let r = validate_saved(&saved(10, 10, 100, 5000, "A", 1.0), &ms, MIN, DEF, true).unwrap();
        assert_eq!(r.w, 260);
        assert_eq!(r.h, 720 - 48);
    }

    #[test]
    fn remember_dimensions_off_uses_default_size() {
        let ms = [mon("A", 0, 0, 1920, 1080, 1.5)];
        let r = validate_saved(&saved(100, 100, 900, 900, "A", 1.5), &ms, MIN, DEF, false).unwrap();
        assert_eq!((r.w, r.h), (510, 720));
    }

    #[test]
    fn default_widget_is_top_right_with_margin() {
        let m = mon("A", 0, 0, 1920, 1080, 1.0);
        assert_eq!(
            default_widget_rect(&m, DEF),
            Rect {
                x: 1920 - 340 - 24,
                y: 24,
                w: 340,
                h: 480
            }
        );
        let hi = mon("B", 1920, 0, 2560, 1440, 2.0);
        assert_eq!(
            default_widget_rect(&hi, DEF),
            Rect {
                x: 1920 + 2560 - 680 - 48,
                y: 48,
                w: 680,
                h: 960
            }
        );
    }

    #[test]
    fn cascade_offsets_avoids_taken_spots_and_stays_on_screen() {
        let m = mon("A", 0, 0, 1920, 1080, 1.0);
        let r = cascade_rect(&m, (100, 100), (300.0, 320.0), 28.0, &[]);
        assert_eq!(
            r,
            Rect {
                x: 128,
                y: 128,
                w: 300,
                h: 320
            }
        );
        let r = cascade_rect(
            &m,
            (100, 100),
            (300.0, 320.0),
            28.0,
            &[(128, 128), (156, 156)],
        );
        assert_eq!((r.x, r.y), (184, 184));
        // Near the bottom-right corner the window is clamped into the work area.
        let r = cascade_rect(&m, (1800, 1000), (300.0, 320.0), 28.0, &[]);
        assert_eq!((r.x, r.y), (1920 - 300, 1032 - 320));
        // HiDPI: step and size scale with the monitor.
        let hi = mon("B", 1920, 0, 2560, 1440, 2.0);
        let r = cascade_rect(&hi, (2000, 100), (300.0, 320.0), 28.0, &[]);
        assert_eq!(
            r,
            Rect {
                x: 2056,
                y: 156,
                w: 600,
                h: 640
            }
        );
        // A clamped spot that is taken restarts from the top-left of the work area.
        let corner = (1920 - 300, 1032 - 320);
        let r = cascade_rect(&m, (1800, 1000), (300.0, 320.0), 28.0, &[corner]);
        assert_ne!((r.x, r.y), corner);
        assert!(r.x >= 0 && r.y >= 0);
    }

    #[test]
    fn centered_and_monitor_lookup() {
        let ms = [
            mon("A", 0, 0, 1920, 1080, 1.0),
            mon("B", 1920, 0, 1920, 1080, 1.0),
        ];
        assert_eq!(
            monitor_at(&ms, 2000.0, 10.0).unwrap().name.as_deref(),
            Some("B")
        );
        assert!(monitor_at(&ms, -5.0, 10.0).is_none());
        let r = centered_rect(&ms[1], (460.0, 64.0));
        assert_eq!(
            r,
            Rect {
                x: 1920 + (1920 - 460) / 2,
                y: (1032 - 64) / 2,
                w: 460,
                h: 64
            }
        );
    }

    #[test]
    fn fitted_rect_scales_with_the_work_area() {
        const MIN: (f64, f64) = (720.0, 480.0);
        const MAX: (f64, f64) = (1440.0, 960.0);
        // 1080p: 80% of the width hits the cap, the height is 80% of the work area.
        let m = mon("A", 0, 0, 1920, 1080, 1.0);
        assert_eq!(
            fitted_rect(&m, 0.8, MIN, MAX),
            Rect {
                x: (1920 - 1440) / 2,
                y: (1032 - 826) / 2,
                w: 1440,
                h: 826
            }
        );
        // Small laptop: 80% on both axes.
        let r = fitted_rect(&mon("A", 0, 0, 1366, 768, 1.0), 0.8, MIN, MAX);
        assert_eq!((r.w, r.h), (1093, 576));
        // Large monitor on the right: capped and centred on that monitor.
        let r = fitted_rect(&mon("B", 1920, 0, 3840, 2160, 1.0), 0.8, MIN, MAX);
        assert_eq!(
            r,
            Rect {
                x: 1920 + (3840 - 1440) / 2,
                y: (2112 - 960) / 2,
                w: 1440,
                h: 960
            }
        );
        // HiDPI: limits are logical pixels.
        let r = fitted_rect(&mon("C", 0, 0, 3840, 2160, 2.0), 0.8, MIN, MAX);
        assert_eq!((r.w, r.h), (2880, 1690));
        // Tiny screen: the minimum gives way to the work area.
        let r = fitted_rect(&mon("D", 0, 0, 800, 600, 1.0), 0.8, MIN, MAX);
        assert_eq!(
            r,
            Rect {
                x: 40,
                y: 36,
                w: 720,
                h: 480
            }
        );
        let r = fitted_rect(&mon("E", 0, 0, 640, 480, 1.0), 0.8, MIN, MAX);
        assert_eq!(
            r,
            Rect {
                x: 0,
                y: 0,
                w: 640,
                h: 432
            }
        );
    }
}
