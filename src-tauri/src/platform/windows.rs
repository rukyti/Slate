//! Windows desktop integration. UNTESTED ON REAL WINDOWS in the build environment: this
//! code is type-checked with `cargo check --target x86_64-pc-windows-gnu` only.
//!
//! Approach (no Explorer injection, no reparenting into WorkerW, no change to any user
//! setting; everything is undone when the mode changes or the widget closes):
//!
//! * Bottom of the z-order: tao's `always_on_bottom` places the window at `HWND_BOTTOM` and
//!   rewrites `hwndInsertAfter` to `HWND_BOTTOM` in every `WM_WINDOWPOSCHANGING`, so clicking
//!   or dragging the widget never raises it above other applications.
//! * `WS_EX_TOOLWINDOW` (and no `WS_EX_APPWINDOW`): not in Alt+Tab or the taskbar. tao
//!   rewrites the extended style whenever its window flags change, so the style is
//!   re-applied after each change (`reapply_styles`).
//! * Desktop mode adds an out-of-context `SetWinEventHook` (no DLL, runs on our main thread's
//!   message loop) for `EVENT_SYSTEM_FOREGROUND` and, for our own process only,
//!   `EVENT_SYSTEM_MINIMIZESTART`:
//!     - when the desktop (`Progman`/`WorkerW`) becomes the foreground window and no other
//!       visible, non-minimised application window overlaps the widget (i.e. Show desktop /
//!       Win+D, or the user clicked an empty desktop), the widget is temporarily made topmost
//!       with `SWP_NOACTIVATE` so it is visible over the shown desktop;
//!     - as soon as any other window becomes foreground, it returns to `HWND_BOTTOM`;
//!     - if the system minimises the widget, it is restored with `SW_SHOWNOACTIVATE`.
//!
//!   Being topmost while nothing else overlaps it never obstructs anything.
//!
//! Sticky-note windows (`note-<id>`) get exactly the same treatment as the widget unless the
//! note is "always on top" (then: topmost, no hooks, normal extended style). Every layered
//! window is kept in one registry; the hooks are installed while at least one registered
//! window is in Desktop mode, and each window is raised/lowered on its own (a note is raised
//! over the shown desktop only if nothing else overlaps that note).
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use slate_core::models::DesktopMode;
use tauri::{AppHandle, WebviewWindow};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowRect, IsIconic, IsWindow, IsWindowVisible, SetWindowPos,
    ShowWindowAsync, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZESTART, GWL_EXSTYLE,
    OBJID_WINDOW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SW_SHOWNOACTIVATE, WINEVENT_OUTOFCONTEXT, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};

/// One layered window (the widget or a sticky note).
struct Entry {
    label: String,
    window: WebviewWindow,
    hwnd: isize,
    /// Keep `WS_EX_TOOLWINDOW` (Bottom/Desktop mode).
    toolwindow: bool,
    /// Desktop mode: raised over the shown desktop by the foreground hook.
    desktop: bool,
    /// Currently raised (temporarily topmost) by the hook.
    raised: bool,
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
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW as get_long, SetWindowLongPtrW as set_long,
};
#[cfg(target_pointer_width = "32")]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowLongW as get_long, SetWindowLongW as set_long,
};

fn entries() -> MutexGuard<'static, Vec<Entry>> {
    match ENTRIES.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

fn set_raised(label: &str, raised: bool) {
    if let Some(e) = entries().iter_mut().find(|e| e.label == label) {
        e.raised = raised;
    }
}

/// Snapshot used outside the lock: (label, window, hwnd, toolwindow, desktop, raised).
type Snapshot = (String, WebviewWindow, HWND, bool, bool, bool);

fn snapshot() -> Vec<Snapshot> {
    entries()
        .iter()
        .map(|e| {
            (
                e.label.clone(),
                e.window.clone(),
                e.hwnd as HWND,
                e.toolwindow,
                e.desktop,
                e.raised,
            )
        })
        .collect()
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
    let (toolwindow, desktop) = match mode {
        None | Some(DesktopMode::Normal) => (false, false),
        Some(DesktopMode::Bottom) => (true, false),
        Some(DesktopMode::Desktop) => (true, true),
    };
    // The task widget is Slate's main window in sticky mode: it keeps a taskbar button
    // (no WS_EX_TOOLWINDOW) so the app is always reachable from the taskbar.
    let toolwindow = toolwindow && w.label() != "widget";
    {
        let mut g = entries();
        g.retain(|e| e.label != w.label());
        g.push(Entry {
            label: w.label().to_string(),
            window: w.clone(),
            hwnd,
            toolwindow,
            desktop,
            raised: false,
        });
    }
    match mode {
        None => {
            let _ = w.set_always_on_bottom(false);
            let _ = w.set_always_on_top(true);
        }
        Some(m) => {
            let _ = w.set_always_on_top(false);
            let _ = w.set_always_on_bottom(m != DesktopMode::Normal);
        }
    }
    sync_hooks();
    apply_toolwindow(hwnd as HWND, toolwindow);
}

pub fn reapply_styles(app: &AppHandle) {
    // Queued behind any pending flag change dispatched to the main thread.
    let r = app.run_on_main_thread(|| {
        for (_, _, hwnd, toolwindow, _, _) in snapshot() {
            apply_toolwindow(hwnd, toolwindow);
        }
    });
    if let Err(e) = r {
        log::warn!("could not dispatch style refresh: {e}");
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

fn apply_toolwindow(hwnd: HWND, toolwindow: bool) {
    if hwnd.is_null() {
        return;
    }
    // SAFETY: plain Win32 calls on a window handle we own; IsWindow guards stale handles.
    unsafe {
        if IsWindow(hwnd) == 0 {
            return;
        }
        let ex = get_long(hwnd, GWL_EXSTYLE) as u32;
        let wanted = if toolwindow {
            (ex | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW
        } else {
            ex & !WS_EX_TOOLWINDOW
        };
        if wanted != ex {
            set_long(hwnd, GWL_EXSTYLE, wanted as _);
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

/// Hooks are needed while any registered window is in Desktop mode.
fn sync_hooks() {
    if entries().iter().any(|e| e.desktop) {
        install_hooks();
    } else {
        uninstall_hooks();
    }
}

fn install_hooks() {
    // SAFETY: out-of-context hooks need no DLL; the callback is a 'static extern fn and the
    // hooks are removed in `uninstall_hooks`. Must run on a thread with a message loop (main).
    unsafe {
        if FG_HOOK.load(Ordering::SeqCst) == 0 {
            let h = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                std::ptr::null_mut(),
                Some(win_event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            if h.is_null() {
                log::warn!("SetWinEventHook(foreground) failed; Show desktop will hide the widget");
            }
            FG_HOOK.store(h as isize, Ordering::SeqCst);
        }
        if MIN_HOOK.load(Ordering::SeqCst) == 0 {
            let h = SetWinEventHook(
                EVENT_SYSTEM_MINIMIZESTART,
                EVENT_SYSTEM_MINIMIZESTART,
                std::ptr::null_mut(),
                Some(win_event),
                GetCurrentProcessId(),
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            if h.is_null() {
                log::warn!("SetWinEventHook(minimize) failed");
            }
            MIN_HOOK.store(h as isize, Ordering::SeqCst);
        }
    }
}

fn uninstall_hooks() {
    for hook in [&FG_HOOK, &MIN_HOOK] {
        let h = hook.swap(0, Ordering::SeqCst);
        if h != 0 {
            // SAFETY: handle returned by SetWinEventHook and not yet unhooked (swapped to 0).
            unsafe { UnhookWinEvent(h as HWINEVENTHOOK) };
        }
    }
    // Anything still raised goes back to the bottom (its entry changed mode meanwhile).
    for (label, w, hwnd, toolwindow, desktop, raised) in snapshot() {
        if raised && !desktop {
            let _ = w.set_always_on_top(false);
            apply_toolwindow(hwnd, toolwindow);
            set_raised(&label, false);
        }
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
    let all = snapshot();
    if all.is_empty() {
        return;
    }
    let ours: Vec<HWND> = all.iter().map(|e| e.2).collect();
    match event {
        EVENT_SYSTEM_FOREGROUND => {
            if ours.contains(&hwnd) {
                return; // user interacting with the widget or a note: keep the current layers
            }
            if is_desktop_class(&class_name(hwnd)) {
                for (label, w, h, toolwindow, desktop, raised) in &all {
                    if !*desktop || *raised || is_covered(*h, ours.clone()) {
                        continue;
                    }
                    if IsIconic(*h) != 0 {
                        ShowWindowAsync(*h, SW_SHOWNOACTIVATE);
                    }
                    let _ = w.set_always_on_bottom(false);
                    let _ = w.set_always_on_top(true);
                    apply_toolwindow(*h, *toolwindow);
                    set_raised(label, true);
                }
            } else {
                for (label, w, h, toolwindow, _, raised) in &all {
                    if *raised {
                        let _ = w.set_always_on_top(false);
                        let _ = w.set_always_on_bottom(true);
                        apply_toolwindow(*h, *toolwindow);
                        set_raised(label, false);
                    }
                }
            }
        }
        EVENT_SYSTEM_MINIMIZESTART if all.iter().any(|e| e.2 == hwnd && e.4) => {
            // A minimise the user asked for (title-bar key / taskbar) is kept.
            if USER_MINIMIZE.swap(0, Ordering::SeqCst) == hwnd as isize {
                return;
            }
            ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE);
        }
        _ => {}
    }
}
