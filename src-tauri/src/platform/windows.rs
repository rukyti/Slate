//! Windows desktop integration. UNTESTED ON REAL WINDOWS in the build environment: this
//! code is type-checked with `cargo clippy --target x86_64-pc-windows-gnu` only.
//!
//! Approach (no Explorer injection, no reparenting into WorkerW, no change to any user
//! setting; everything is undone when the mode changes or the window closes):
//!
//! * Bottom of the z-order: tao's `always_on_bottom` places the window at `HWND_BOTTOM` and
//!   rewrites `hwndInsertAfter` to `HWND_BOTTOM` in every `WM_WINDOWPOSCHANGING`, so dragging
//!   the widget or another app's activity never raises it.
//! * Bottom and Desktop mode add an out-of-context `SetWinEventHook` (no DLL, runs on our main
//!   thread's message loop) for `EVENT_SYSTEM_FOREGROUND`:
//!     - when one of our windows becomes foreground (click, Alt+Tab, taskbar), the widget and
//!       every bottom-pinned note are lifted: keep-below is cleared (otherwise tao would push
//!       the activated window straight back down) and they move to `HWND_TOP` without being
//!       activated;
//!     - when another application becomes foreground, Bottom-mode windows go back to
//!       `HWND_BOTTOM`; Slate's own unregistered windows (dashboard, quick add, dialogs) leave
//!       the layers alone.
//! * Desktop mode is not pinned to the bottom (that hid notes from view as soon as another
//!   app was used): it is an ordinary window that also handles Show desktop, plus
//!   `EVENT_SYSTEM_MINIMIZESTART` for our own process:
//!     - when the desktop (`Progman`/`WorkerW`) becomes the foreground window and no other
//!       visible, non-minimised application window overlaps the widget (i.e. Show desktop /
//!       Win+D, or the user clicked an empty desktop), the widget is temporarily made topmost
//!       with `SWP_NOACTIVATE` so it is visible over the shown desktop;
//!     - as soon as another application becomes foreground, it drops back just under it;
//!     - if the system minimises the widget, it is restored with `SW_SHOWNOACTIVATE`.
//!
//!   Being topmost while nothing else overlaps it never obstructs anything.
//!
//! The widget keeps its taskbar button; notes have none (tao's `skip_taskbar` removes the
//! button through `ITaskbarList`, without `WS_EX_TOOLWINDOW`), and both appear in Alt+Tab.
//!
//! Sticky-note windows (`note-<id>`) get exactly the same treatment as the widget unless the
//! note is "always on top" (then: topmost, no hooks). Every layered window is kept in one
//! registry; each hook is installed while at least one registered window needs it, and each
//! window is raised over the shown desktop on its own (a note only if nothing else overlaps
//! that note).
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use slate_core::models::DesktopMode;
use tauri::{AppHandle, WebviewWindow};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible, SetWindowPos, ShowWindowAsync, EVENT_SYSTEM_FOREGROUND,
    EVENT_SYSTEM_MINIMIZESTART, GWL_EXSTYLE, HWND_TOP, OBJID_WINDOW, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SW_SHOWNOACTIVATE, WINEVENT_OUTOFCONTEXT, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

/// One layered window (the widget or a sticky note).
#[derive(Clone)]
struct Entry {
    label: String,
    window: WebviewWindow,
    hwnd: isize,
    /// Bottom or Desktop mode (Bottom mode alone is pinned to the bottom of the z-order).
    bottom: bool,
    /// Desktop mode: raised over the shown desktop by the foreground hook.
    desktop: bool,
    /// Currently raised (temporarily topmost) over the shown desktop.
    raised: bool,
    /// Currently lifted to the top because Slate was switched to.
    lifted: bool,
}

impl Entry {
    fn hwnd(&self) -> HWND {
        self.hwnd as HWND
    }
}

/// Registry of layered windows. Only touched on the main thread (layer changes are
/// dispatched there and the hook callback runs there); never held across window calls.
static ENTRIES: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static FG_HOOK: AtomicIsize = AtomicIsize::new(0);
static MIN_HOOK: AtomicIsize = AtomicIsize::new(0);
/// HWND of a window the user just chose to minimise; the Desktop-mode minimise guard lets
/// that one minimise through.
static USER_MINIMIZE: AtomicIsize = AtomicIsize::new(0);

/// Mark `window`'s next minimise as user-requested (not a Show-desktop side effect).
pub fn allow_user_minimize(window: &WebviewWindow) {
    if let Ok(h) = window.hwnd() {
        USER_MINIMIZE.store(h.0 as isize, Ordering::SeqCst);
    }
}

#[cfg(target_pointer_width = "64")]
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW as get_long;
#[cfg(target_pointer_width = "32")]
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongW as get_long;

fn entries() -> MutexGuard<'static, Vec<Entry>> {
    match ENTRIES.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

fn set_state(label: &str, raised: bool, lifted: bool) {
    if let Some(e) = entries().iter_mut().find(|e| e.label == label) {
        e.raised = raised;
        e.lifted = lifted;
    }
}

pub fn apply_widget_layer(app: &AppHandle, window: &WebviewWindow, mode: DesktopMode) {
    dispatch(app, window, Some(mode));
}

/// Notes: `on_top` makes the window topmost and skips the desktop layer; otherwise the note
/// gets the widget's treatment for `mode`.
pub fn apply_note_layer(app: &AppHandle, window: &WebviewWindow, mode: DesktopMode, on_top: bool) {
    dispatch(app, window, if on_top { None } else { Some(mode) });
}

fn dispatch(app: &AppHandle, window: &WebviewWindow, mode: Option<DesktopMode>) {
    let w = window.clone();
    if let Err(e) = app.run_on_main_thread(move || apply_on_main(&w, mode)) {
        log::warn!("could not dispatch window layer change: {e}");
    }
}

/// `mode == None`: always on top.
fn apply_on_main(w: &WebviewWindow, mode: Option<DesktopMode>) {
    let hwnd = match w.hwnd() {
        Ok(h) => h.0 as isize,
        Err(e) => {
            log::warn!("{} HWND unavailable: {e}", w.label());
            return;
        }
    };
    let (bottom, desktop) = match mode {
        None | Some(DesktopMode::Normal) => (false, false),
        Some(DesktopMode::Bottom) => (true, false),
        Some(DesktopMode::Desktop) => (true, true),
    };
    {
        let mut g = entries();
        g.retain(|e| e.label != w.label());
        g.push(Entry {
            label: w.label().to_string(),
            window: w.clone(),
            hwnd,
            bottom,
            desktop,
            raised: false,
            lifted: false,
        });
    }
    if mode.is_none() {
        let _ = w.set_always_on_bottom(false);
        let _ = w.set_always_on_top(true);
    } else {
        let _ = w.set_always_on_top(false);
        // Desktop mode stays an ordinary window: forcing it to HWND_BOTTOM hid it from view
        // (behind other apps, or behind the desktop itself) as soon as another app was used.
        let _ = w.set_always_on_bottom(bottom && !desktop);
    }
    sync_hooks();
    // A window opened with focus (a new note, switching back from the dashboard) became the
    // foreground window before it was registered here, so the hook didn't lift it: do it now.
    // SAFETY: GetForegroundWindow has no preconditions.
    if bottom && unsafe { GetForegroundWindow() } as isize == hwnd {
        // Clone out first: `lift` takes the registry lock again.
        let entry = entries().iter().find(|e| e.hwnd == hwnd).cloned();
        if let Some(e) = entry {
            lift(&e);
        }
    }
}

/// A layered window was destroyed (called on the main thread from the window event).
pub fn window_destroyed(label: &str) {
    entries().retain(|e| e.label != label);
    sync_hooks();
}

pub fn widget_destroyed() {
    window_destroyed("widget");
}

/// The foreground hook is needed while any window is bottom-pinned, the minimise guard only
/// in Desktop mode.
fn sync_hooks() {
    let (bottom, desktop) = {
        let g = entries();
        (g.iter().any(|e| e.bottom), g.iter().any(|e| e.desktop))
    };
    set_hook(&FG_HOOK, bottom, EVENT_SYSTEM_FOREGROUND, 0);
    // SAFETY: trivial query of our own process id.
    let pid = unsafe { GetCurrentProcessId() };
    set_hook(&MIN_HOOK, desktop, EVENT_SYSTEM_MINIMIZESTART, pid);
}

fn set_hook(slot: &AtomicIsize, wanted: bool, event: u32, pid: u32) {
    let current = slot.load(Ordering::SeqCst);
    if wanted && current == 0 {
        // SAFETY: out-of-context hooks need no DLL; the callback is a 'static extern fn and
        // the hook is removed below. Must run on a thread with a message loop (main).
        let h = unsafe {
            SetWinEventHook(
                event,
                event,
                std::ptr::null_mut(),
                Some(win_event),
                pid,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if h.is_null() {
            log::warn!("SetWinEventHook({event:#x}) failed");
        }
        slot.store(h as isize, Ordering::SeqCst);
    } else if !wanted && current != 0 {
        slot.store(0, Ordering::SeqCst);
        // SAFETY: handle returned by SetWinEventHook and not yet unhooked (slot cleared).
        unsafe { UnhookWinEvent(current as HWINEVENTHOOK) };
    }
}

/// Lift a bottom-pinned window above other apps without activating it. Clearing tao's
/// keep-below flag first stops it from rewriting the move back to `HWND_BOTTOM`.
fn lift(e: &Entry) {
    if e.raised {
        let _ = e.window.set_always_on_top(false);
    }
    let _ = e.window.set_always_on_bottom(false);
    // SAFETY: plain z-order change on a window we own.
    unsafe {
        SetWindowPos(
            e.hwnd(),
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
        );
    }
    set_state(&e.label, false, true);
}

/// Another app became foreground (`fg`). Keep-below windows go back down; Desktop-mode windows
/// only drop the topmost flag from Show desktop and settle just under `fg`, where they stay.
fn sink(e: &Entry, fg: HWND) {
    if e.raised {
        let _ = e.window.set_always_on_top(false);
        // Placing under a topmost window would make ours topmost too.
        // SAFETY: style query and z-order change on valid window handles.
        unsafe {
            if e.desktop && get_long(fg, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0 {
                SetWindowPos(
                    e.hwnd(),
                    fg,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                );
            }
        }
    }
    if !e.desktop {
        let _ = e.window.set_always_on_bottom(true);
    }
    set_state(&e.label, false, false);
}

fn is_own_process(hwnd: HWND) -> bool {
    let mut pid = 0u32;
    // SAFETY: `pid` is a valid out pointer for the duration of the call.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
        pid == GetCurrentProcessId()
    }
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    // SAFETY: buffer length passed matches the buffer.
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn is_desktop_class(name: &str) -> bool {
    name == "Progman" || name == "WorkerW"
}

fn is_shell_chrome(name: &str) -> bool {
    is_desktop_class(name) || name == "Shell_TrayWnd" || name == "Shell_SecondaryTrayWnd"
}

struct CoverQuery {
    /// Our own layered windows: never count as covering each other.
    ignore: Vec<HWND>,
    rect: RECT,
    covered: bool,
}

fn intersects(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

unsafe extern "system" fn enum_cover(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
    let q = &mut *(lparam as *mut CoverQuery);
    if q.ignore.contains(&hwnd) || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
        return 1;
    }
    let ex = get_long(hwnd, GWL_EXSTYLE) as u32;
    if ex & (WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE) != 0 {
        return 1;
    }
    let mut cloaked: u32 = 0;
    let hr = DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED as u32,
        &mut cloaked as *mut u32 as *mut _,
        std::mem::size_of::<u32>() as u32,
    );
    if hr == 0 && cloaked != 0 {
        return 1; // on another virtual desktop or a suspended UWP frame
    }
    if is_shell_chrome(&class_name(hwnd)) {
        return 1;
    }
    let mut r = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if GetWindowRect(hwnd, &mut r) != 0
        && r.right > r.left
        && r.bottom > r.top
        && intersects(&r, &q.rect)
    {
        q.covered = true;
        return 0; // stop enumeration
    }
    1
}

fn is_covered(target: HWND, ignore: Vec<HWND>) -> bool {
    let mut q = CoverQuery {
        ignore,
        rect: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        covered: false,
    };
    // SAFETY: `q` outlives the synchronous EnumWindows call.
    unsafe {
        if GetWindowRect(target, &mut q.rect) == 0 {
            return true;
        }
        EnumWindows(Some(enum_cover), &mut q as *mut CoverQuery as LPARAM);
    }
    q.covered
}

unsafe extern "system" fn win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if id_object != OBJID_WINDOW || hwnd.is_null() {
        return;
    }
    let all = entries().clone();
    if all.is_empty() {
        return;
    }
    match event {
        EVENT_SYSTEM_FOREGROUND => {
            if let Some(active) = all.iter().find(|e| e.hwnd() == hwnd) {
                if !active.bottom {
                    return;
                }
                // Slate was switched to: bring the whole group up, the activated window last
                // so it ends up on top.
                for e in all.iter().filter(|e| e.bottom && e.hwnd != active.hwnd) {
                    lift(e);
                }
                lift(active);
            } else if is_desktop_class(&class_name(hwnd)) {
                let ours: Vec<HWND> = all.iter().map(Entry::hwnd).collect();
                for e in &all {
                    if !e.desktop || e.raised || is_covered(e.hwnd(), ours.clone()) {
                        continue;
                    }
                    if IsIconic(e.hwnd()) != 0 {
                        ShowWindowAsync(e.hwnd(), SW_SHOWNOACTIVATE);
                    }
                    let _ = e.window.set_always_on_bottom(false);
                    let _ = e.window.set_always_on_top(true);
                    set_state(&e.label, true, false);
                }
            } else if !is_own_process(hwnd) {
                for e in all.iter().filter(|e| e.raised || e.lifted) {
                    sink(e, hwnd);
                }
            }
        }
        EVENT_SYSTEM_MINIMIZESTART if all.iter().any(|e| e.hwnd() == hwnd && e.desktop) => {
            // A minimise from the title-bar key or the taskbar is kept.
            if USER_MINIMIZE.swap(0, Ordering::SeqCst) == hwnd as isize {
                return;
            }
            ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE);
        }
        _ => {}
    }
}
