//! Linux (X11 / Wayland) integration.
//!
//! X11: `_NET_WM_STATE_BELOW` (GTK keep-below) + skip taskbar/pager + sticky (all
//! workspaces). This is "keep below", not a desktop layer: KWin/Mutter "Show desktop" may
//! still hide the widget.
//!
//! Wayland: xdg-shell has no keep-below or global positioning, so a native Wayland widget
//! is an ordinary window. On KDE Plasma, in Desktop mode, Slate sets GDK_BACKEND=x11 at
//! process start (before GTK is initialised by tao's event loop) so the widget runs through
//! XWayland, where KWin honours keep-below. See `maybe_force_x11`.
//!
//! Sticky notes use the same hints (`apply_note_layer`), or keep-above when "always on top".
use std::path::Path;

use slate_core::models::{DesktopMode, Settings};
use tauri::{AppHandle, WebviewWindow};

pub fn apply_widget_layer(app: &AppHandle, window: &WebviewWindow, mode: DesktopMode) {
    let below = mode != DesktopMode::Normal;
    let sticky = mode == DesktopMode::Desktop;
    if let Err(e) = window.set_always_on_bottom(below) {
        log::warn!("set_always_on_bottom failed: {e}");
    }
    if let Err(e) = window.set_visible_on_all_workspaces(sticky) {
        log::warn!("set_visible_on_all_workspaces failed: {e}");
    }
    let is_widget = window.label() == "widget";
    let w = window.clone();
    // GTK objects are only usable on the main thread.
    let dispatched = app.run_on_main_thread(move || match w.gtk_window() {
        Ok(gw) => {
            use gtk::prelude::GtkWindowExt;
            // The task widget keeps a taskbar entry (it is the app's main window in sticky
            // mode); sticky notes do not.
            gw.set_skip_taskbar_hint(!is_widget);
            gw.set_skip_pager_hint(below && !is_widget);
        }
        Err(e) => log::warn!("gtk window unavailable: {e}"),
    });
    if let Err(e) = dispatched {
        log::warn!("could not dispatch window hints: {e}");
    }
}

/// Sticky notes: `on_top` uses keep-above (`_NET_WM_STATE_ABOVE`) and no keep-below or
/// sticky; otherwise exactly the widget's hints for `mode`. Native Wayland ignores both.
pub fn apply_note_layer(app: &AppHandle, window: &WebviewWindow, mode: DesktopMode, on_top: bool) {
    if !on_top {
        if let Err(e) = window.set_always_on_top(false) {
            log::warn!("set_always_on_top failed: {e}");
        }
        apply_widget_layer(app, window, mode);
        return;
    }
    if let Err(e) = window.set_always_on_bottom(false) {
        log::warn!("set_always_on_bottom failed: {e}");
    }
    if let Err(e) = window.set_visible_on_all_workspaces(false) {
        log::warn!("set_visible_on_all_workspaces failed: {e}");
    }
    if let Err(e) = window.set_always_on_top(true) {
        log::warn!("set_always_on_top failed: {e}");
    }
    let w = window.clone();
    let dispatched = app.run_on_main_thread(move || match w.gtk_window() {
        Ok(gw) => {
            use gtk::prelude::GtkWindowExt;
            gw.set_skip_taskbar_hint(true);
            gw.set_skip_pager_hint(false);
        }
        Err(e) => log::warn!("gtk window unavailable: {e}"),
    });
    if let Err(e) = dispatched {
        log::warn!("could not dispatch window hints: {e}");
    }
}

/// Decide whether to run through XWayland. Pure for testing.
pub fn should_force_x11(
    gdk_backend_set: bool,
    session: &str,
    x_display: bool,
    desktop: Option<&str>,
    mode: DesktopMode,
) -> bool {
    !gdk_backend_set
        && session == "wayland"
        && x_display
        && desktop.is_some_and(|d| d.to_ascii_uppercase().contains("KDE"))
        && mode == DesktopMode::Desktop
}

/// Must be called before `tauri::Builder::build` (GTK reads GDK_BACKEND in `gtk::init`,
/// which tao calls when the event loop is created) and while the process is still
/// single-threaded (setting environment variables is not thread-safe).
/// Returns true when GDK_BACKEND=x11 was set.
pub fn maybe_force_x11(data_dir: Option<&Path>) -> bool {
    let session = super::detect_unix_session(
        std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
        std::env::var_os("WAYLAND_DISPLAY").is_some(),
        std::env::var_os("DISPLAY").is_some(),
    );
    let gdk_set = std::env::var_os("GDK_BACKEND").is_some();
    let x_display = std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty());
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
    // Cheap checks first: only read the database when everything else says yes.
    if !should_force_x11(
        gdk_set,
        &session,
        x_display,
        desktop.as_deref(),
        DesktopMode::Desktop,
    ) {
        return false;
    }
    let mode = data_dir
        .map(read_desktop_mode)
        .unwrap_or(DesktopMode::Desktop);
    if mode != DesktopMode::Desktop {
        return false;
    }
    std::env::set_var("GDK_BACKEND", "x11");
    true
}

/// Read `settings.widget.desktop_mode` without creating, migrating or locking the database
/// (read-only connection). Any problem yields the default (Desktop).
fn read_desktop_mode(data_dir: &Path) -> DesktopMode {
    use rusqlite::{Connection, OpenFlags};
    let path = data_dir.join(slate_core::DB_FILE_NAME);
    if !path.exists() {
        return DesktopMode::Desktop;
    }
    let read = || -> Option<DesktopMode> {
        let conn = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .ok()?;
        let raw: String = conn
            .query_row("SELECT value FROM settings WHERE key = 'app'", [], |r| {
                r.get(0)
            })
            .ok()?;
        let s: Settings = serde_json::from_str(&raw).ok()?;
        Some(s.widget.desktop_mode)
    };
    read().unwrap_or(DesktopMode::Desktop)
}

/// WebKitGTK's DMA-BUF renderer (accelerated compositing) costs ~85 MB of extra private
/// memory in the web process for Slate's small, mostly static pages (measured: whole-tree
/// USS 251 MB -> 126 MB under Xvfb). The widget gains nothing visible from it, so Slate
/// disables it by default. Users can opt back in with `SLATE_WEBKIT_GPU=1`; an explicit
/// `WEBKIT_DISABLE_DMABUF_RENDERER` in the environment is always respected.
/// Must run before any other thread starts (env mutation).
pub fn prefer_low_memory_webkit() {
    if std::env::var_os("SLATE_WEBKIT_GPU").is_some()
        || std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_some()
    {
        return;
    }
    // SAFETY: called from `run()` before Tauri, GTK or any other thread is started.
    unsafe { std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1") };
}

/// Whether a tray backend library can be loaded (same names libappindicator-sys tries).
pub fn appindicator_library_present() -> bool {
    const NAMES: [&str; 4] = [
        "libayatana-appindicator3.so.1",
        "libappindicator3.so.1",
        "libayatana-appindicator3.so",
        "libappindicator3.so",
    ];
    // SAFETY: loading these well-known shared libraries runs only their ELF constructors,
    // exactly as the tray backend itself would do moments later.
    NAMES
        .iter()
        .any(|n| unsafe { libloading::Library::new(*n) }.is_ok())
}

/// Is a StatusNotifierItem host available? libayatana-appindicator registers the tray icon
/// with `org.kde.StatusNotifierWatcher`; without a watcher the icon is never displayed
/// (e.g. GNOME without the AppIndicator extension), even though creating it succeeds.
pub fn status_notifier_available() -> bool {
    use gtk::gio;
    use gtk::glib::{prelude::ToVariant, VariantTy};
    let conn = match gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) {
        Ok(c) => c,
        Err(e) => {
            log::warn!("no D-Bus session bus: {e}");
            return false;
        }
    };
    let reply = conn.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&("org.kde.StatusNotifierWatcher",).to_variant()),
        VariantTy::new("(b)").ok(),
        gio::DBusCallFlags::NONE,
        1000,
        None::<&gio::Cancellable>,
    );
    match reply {
        Ok(v) => v.get::<(bool,)>().map(|(b,)| b).unwrap_or(false),
        Err(e) => {
            log::warn!("StatusNotifierWatcher query failed: {e}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forces_x11_only_for_kde_wayland_desktop_mode() {
        assert!(should_force_x11(
            false,
            "wayland",
            true,
            Some("KDE"),
            DesktopMode::Desktop
        ));
        assert!(
            !should_force_x11(true, "wayland", true, Some("KDE"), DesktopMode::Desktop),
            "user choice wins"
        );
        assert!(!should_force_x11(
            false,
            "x11",
            true,
            Some("KDE"),
            DesktopMode::Desktop
        ));
        assert!(
            !should_force_x11(false, "wayland", false, Some("KDE"), DesktopMode::Desktop),
            "no XWayland"
        );
        assert!(!should_force_x11(
            false,
            "wayland",
            true,
            Some("GNOME"),
            DesktopMode::Desktop
        ));
        assert!(!should_force_x11(
            false,
            "wayland",
            true,
            Some("KDE"),
            DesktopMode::Bottom
        ));
    }

    #[test]
    fn missing_database_defaults_to_desktop_mode() {
        let dir = std::env::temp_dir().join("slate-no-such-dir-for-test");
        assert_eq!(read_desktop_mode(&dir), DesktopMode::Desktop);
    }
}
