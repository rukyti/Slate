//! Platform integration behind one small interface.
//!
//! * `apply_widget_layer` puts the widget in the requested desktop mode and reports what
//!   was actually achieved (see docs/PLATFORM.md for the per-platform matrix).
//! * `SessionInfo` describes the windowing session (Windows / X11 / Wayland).
//!
//! All OS-specific code lives in `platform::windows` and `platform::linux`.
use slate_core::models::DesktopMode;
use tauri::{AppHandle, WebviewWindow};

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(windows)]
pub mod windows;

/// What the widget layering actually achieved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerOutcome {
    /// Windows "desktop" mode: kept at the bottom of the z-order and re-surfaced when the
    /// desktop is shown (Win+D / Show desktop). Not embedded in Explorer's desktop window.
    #[cfg_attr(not(windows), allow(dead_code))]
    KeepBelowDesktopAware,
    /// The window manager was asked to keep the widget below other windows.
    KeepBelow,
    /// Keep-below through XWayland on a Wayland session (GDK_BACKEND=x11 was set at start).
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    KeepBelowXwayland,
    /// Ordinary non-topmost window (requested, or the only thing the platform allows).
    Normal,
}

impl LayerOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::KeepBelowDesktopAware => "keep-below-desktop-aware",
            Self::KeepBelow => "keep-below",
            Self::KeepBelowXwayland => "keep-below-xwayland",
            Self::Normal => "normal-window",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SessionInfo {
    /// "windows", "x11", "wayland" or "unknown" (the user's session, not our backend).
    pub session_type: String,
    pub desktop: Option<String>,
    /// GDK_BACKEND=x11 was set by Slate at start so the widget runs through XWayland.
    pub forced_x11: bool,
}

impl SessionInfo {
    pub fn detect(forced_x11: bool) -> Self {
        #[cfg(windows)]
        let session_type = "windows".to_string();
        #[cfg(not(windows))]
        let session_type = detect_unix_session(
            std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
            std::env::var_os("WAYLAND_DISPLAY").is_some(),
            std::env::var_os("DISPLAY").is_some(),
        );
        let desktop = std::env::var("XDG_CURRENT_DESKTOP")
            .ok()
            .filter(|s| !s.trim().is_empty());
        Self {
            session_type,
            desktop,
            forced_x11,
        }
    }

    pub fn is_wayland(&self) -> bool {
        self.session_type == "wayland"
    }

    /// The process talks to the compositor through the native Wayland protocol.
    pub fn native_wayland(&self) -> bool {
        if !self.is_wayland() || self.forced_x11 {
            return false;
        }
        // A user-set GDK_BACKEND=x11 also means XWayland.
        !matches!(std::env::var("GDK_BACKEND").ok().as_deref(), Some(b) if b.starts_with("x11"))
    }

    pub fn is_kde(&self) -> bool {
        self.desktop
            .as_deref()
            .is_some_and(|d| d.to_ascii_uppercase().contains("KDE"))
    }

    /// Global shortcuts need RegisterHotKey (Windows) or XGrabKey on a real X11 session.
    /// On Wayland (even through XWayland) key grabs only see keys while an X11 window has
    /// focus, so they are reported as unsupported rather than half-working.
    pub fn global_shortcuts_unsupported_reason(&self) -> Option<String> {
        match self.session_type.as_str() {
            "windows" | "x11" => None,
            "wayland" => Some(
                "Wayland does not let applications register global shortcuts. Bind the shortcut in your desktop settings instead: \
                 KDE Plasma 6: System Settings > Keyboard > Shortcuts > Add New > Command or Script; GNOME: Settings > Keyboard > \
                 Custom Shortcuts. Use the commands `slate --quick-add`, `slate --open` and `slate --toggle-widget`."
                    .into(),
            ),
            _ => Some("No X11 or Wayland display was detected, so global shortcuts are unavailable.".into()),
        }
    }
}

#[cfg(not(windows))]
pub fn detect_unix_session(
    xdg_session_type: Option<&str>,
    wayland_display: bool,
    x_display: bool,
) -> String {
    match xdg_session_type
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("wayland") => "wayland".into(),
        Some("x11") => "x11".into(),
        _ if wayland_display => "wayland".into(),
        _ if x_display => "x11".into(),
        _ => "unknown".into(),
    }
}

/// Apply `mode` to the widget and report the effective result. Platform calls that must run
/// on the main thread are dispatched there; the outcome is determined synchronously.
pub fn apply_widget_layer(
    app: &AppHandle,
    window: &WebviewWindow,
    mode: DesktopMode,
    session: &SessionInfo,
) -> LayerOutcome {
    #[cfg(windows)]
    {
        windows::apply_widget_layer(app, window, mode);
        expected_outcome(mode, session)
    }
    #[cfg(target_os = "linux")]
    {
        linux::apply_widget_layer(app, window, mode);
        expected_outcome(mode, session)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = app;
        let below = mode != DesktopMode::Normal;
        if let Err(e) = window.set_always_on_bottom(below) {
            log::warn!("set_always_on_bottom failed: {e}");
        }
        expected_outcome(mode, session)
    }
}

/// Layer a sticky-note window. `on_top` notes are topmost and skip the desktop layer; the
/// others get the same treatment as the widget for `mode` (keep-below, Show-desktop handling
/// on Windows, sticky on Linux in Desktop mode). Dispatches to the main thread as needed.
pub fn apply_note_layer(app: &AppHandle, window: &WebviewWindow, mode: DesktopMode, on_top: bool) {
    #[cfg(windows)]
    windows::apply_note_layer(app, window, mode, on_top);
    #[cfg(target_os = "linux")]
    linux::apply_note_layer(app, window, mode, on_top);
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = app;
        if on_top {
            let _ = window.set_always_on_bottom(false);
            let _ = window.set_always_on_top(true);
        } else {
            let _ = window.set_always_on_top(false);
            let _ = window.set_always_on_bottom(mode != DesktopMode::Normal);
        }
    }
}

/// Whether `mode` pins a window below others from the moment it is created. Windows keeps
/// Desktop mode an ordinary window (pinning it hid notes as soon as another app was used).
pub fn starts_below(mode: DesktopMode) -> bool {
    match mode {
        DesktopMode::Normal => false,
        DesktopMode::Bottom => true,
        DesktopMode::Desktop => !cfg!(windows),
    }
}

/// Called when a note window is destroyed.
pub fn note_destroyed(label: &str) {
    #[cfg(windows)]
    windows::window_destroyed(label);
    #[cfg(not(windows))]
    let _ = label;
}

/// The outcome `mode` yields on this platform/session (also reported while the widget is
/// hidden and therefore has no window).
pub fn expected_outcome(mode: DesktopMode, session: &SessionInfo) -> LayerOutcome {
    if mode == DesktopMode::Normal {
        return LayerOutcome::Normal;
    }
    if cfg!(windows) {
        return if mode == DesktopMode::Desktop {
            LayerOutcome::KeepBelowDesktopAware
        } else {
            LayerOutcome::KeepBelow
        };
    }
    if session.native_wayland() {
        LayerOutcome::Normal
    } else if session.is_wayland() {
        LayerOutcome::KeepBelowXwayland
    } else {
        LayerOutcome::KeepBelow
    }
}

/// Let a user-requested minimise through the Desktop-mode minimise guard (Windows only).
pub fn allow_user_minimize(window: &WebviewWindow) {
    #[cfg(windows)]
    windows::allow_user_minimize(window);
    #[cfg(not(windows))]
    let _ = window;
}

/// Called when the widget window is destroyed.
pub fn widget_destroyed() {
    #[cfg(windows)]
    windows::widget_destroyed();
}

/// Honest notes for platform_info.
pub fn notes(session: &SessionInfo, layer: LayerOutcome, tray_available: bool) -> Vec<String> {
    let mut n = Vec::new();
    match layer {
        LayerOutcome::KeepBelowDesktopAware => n.push(
            "Desktop mode on Windows keeps the widget and notes at the bottom of the window stack until you switch to them (click, \
             Alt+Tab or the taskbar), and brings them back above the desktop when you use Show desktop (Win+D). They are not embedded \
             inside Explorer's desktop window."
                .into(),
        ),
        LayerOutcome::KeepBelow => n.push(
            "The window manager is asked to keep the widget below other windows. It is still an ordinary window: \"Show desktop\" may \
             hide it like other windows."
                .into(),
        ),
        LayerOutcome::KeepBelowXwayland => n.push(
            "Wayland has no way for apps to stay below other windows, so Slate runs through XWayland (GDK_BACKEND=x11) where KWin honours \
             keep-below. On fractional scaling the widget may look slightly blurry; choose Bottom or Normal mode and restart Slate to use \
             native Wayland, or create a KWin Window Rule (System Settings > Window Management > Window Rules: Window class \"slate\", \
             Keep below = Force)."
                .into(),
        ),
        LayerOutcome::Normal if session.native_wayland() => {
            n.push(
                "Wayland does not allow applications to keep a window below others or to place it on the desktop layer; the widget is an \
                 ordinary window."
                    .into(),
            );
            if session.is_kde() {
                n.push(
                    "KDE Plasma: add a Window Rule (System Settings > Window Management > Window Rules, Window class \"slate\": Keep below = \
                     Force, Skip taskbar = Force), or choose Desktop mode and restart Slate to use XWayland keep-below."
                        .into(),
                );
            }
        }
        LayerOutcome::Normal => n.push("The widget is an ordinary window (Normal mode).".into()),
    }
    if session.native_wayland() {
        n.push(
            "Wayland compositors decide window placement; saved widget positions may be ignored."
                .into(),
        );
    }
    if let Some(reason) = session.global_shortcuts_unsupported_reason() {
        n.push(reason);
    }
    if !tray_available {
        n.push(
            "No system tray (StatusNotifier) host was found. The widget cannot be hidden unless the main window is open; run Slate again \
             to show the widget and main window."
                .into(),
        );
    }
    #[cfg(target_os = "linux")]
    if tray_available {
        n.push("On Linux the tray icon opens its menu on click; use \"Open Slate\" in the menu to open the main window.".into());
    }
    n
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn session_detection_prefers_xdg_session_type() {
        assert_eq!(detect_unix_session(Some("wayland"), false, true), "wayland");
        assert_eq!(detect_unix_session(Some("x11"), true, true), "x11");
        assert_eq!(detect_unix_session(Some("tty"), true, false), "wayland");
        assert_eq!(detect_unix_session(None, false, true), "x11");
        assert_eq!(detect_unix_session(None, false, false), "unknown");
    }

    #[test]
    fn shortcuts_unsupported_on_wayland_only() {
        let s = |t: &str| SessionInfo {
            session_type: t.into(),
            desktop: None,
            forced_x11: false,
        };
        assert!(s("x11").global_shortcuts_unsupported_reason().is_none());
        assert!(s("wayland")
            .global_shortcuts_unsupported_reason()
            .unwrap()
            .contains("--quick-add"));
        assert!(s("unknown").global_shortcuts_unsupported_reason().is_some());
    }

    #[test]
    fn expected_outcomes_on_unix_sessions() {
        let s = |t: &str, forced: bool| SessionInfo {
            session_type: t.into(),
            desktop: Some("KDE".into()),
            forced_x11: forced,
        };
        assert_eq!(
            expected_outcome(DesktopMode::Desktop, &s("x11", false)),
            LayerOutcome::KeepBelow
        );
        assert_eq!(
            expected_outcome(DesktopMode::Normal, &s("x11", false)),
            LayerOutcome::Normal
        );
        assert_eq!(
            expected_outcome(DesktopMode::Desktop, &s("wayland", true)),
            LayerOutcome::KeepBelowXwayland
        );
        if std::env::var_os("GDK_BACKEND").is_none() {
            assert_eq!(
                expected_outcome(DesktopMode::Bottom, &s("wayland", false)),
                LayerOutcome::Normal
            );
        }
    }
}
