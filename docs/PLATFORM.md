# Platform integration

How Slate's desktop shell (`src-tauri/src`) behaves on each platform, what was verified and
what was not. "Untested here" means the code compiles for that target but has not been run
on that system in the development environment.

## 1. The widget's desktop layer

Slate has three widget modes (`settings.widget.desktopMode`). `platform_info` reports what
the current platform actually achieved in `widgetLayerEffective`:

| Value | Meaning |
|---|---|
| `keep-below-desktop-aware` | Windows only. An ordinary window that stays where you leave it, and is brought back over the desktop on Show desktop (Win+D). |
| `keep-below` | The window manager is asked to keep the widget below normal windows. |
| `keep-below-xwayland` | Keep-below through XWayland on a Wayland session (KDE Plasma, Desktop mode). |
| `normal-window` | Ordinary non-topmost window. |

None of these is a "genuine desktop layer" (a window owned by the desktop shell, drawn
between the wallpaper and the icons). Slate deliberately does not do that on any platform;
the reasons are below.

### Summary matrix

| Platform | Desktop mode | Bottom mode | Normal mode | Status |
|---|---|---|---|---|
| Windows 11 | normal window + Show-desktop aware | keep-below | normal window | untested here (type-checked only) |
| Windows 10 | same as Windows 11 (same Win32 APIs) | keep-below | normal window | untested here |
| KDE Plasma 6, X11 | keep-below, sticky, skip taskbar/pager | keep-below, skip taskbar/pager | normal window | X11 hints verified under Xvfb + openbox; not on KWin |
| KDE Plasma 6, Wayland | keep-below via XWayland (GDK_BACKEND=x11 set at start) | normal window (Wayland) | normal window | untested here |
| GNOME, X11 | keep-below, sticky | keep-below | normal window | untested here (Mutter honours `_NET_WM_STATE_BELOW`) |
| GNOME, Wayland | normal window | normal window | normal window | untested here |
| Other X11 WMs | keep-below if the WM supports EWMH `_NET_WM_STATE_BELOW` | same | normal window | verified with openbox |

### Windows 10/11

Investigation:

* **Reparenting into `WorkerW`/`Progman`** (the "wallpaper engine" trick: send the
  undocumented `0x052C` message to Progman, then `SetParent` into the spawned WorkerW) gives a
  true desktop-layer window, but it relies on undocumented Explorer internals that changed in
  Windows 11 24H2 (WorkerW is now a child of Progman), breaks when Explorer restarts, has
  known input and DPI problems for child windows hosting WebView2, and Slate avoids
  relying on it without a safe fallback. Not used.
* **Explorer injection / shell hooks with DLLs**: deliberately avoided. Not used.
* **Changing desktop settings** (e.g. disabling Show desktop or Aero Peek): deliberately avoided. Not used.

What Slate does (`platform/windows.rs`):

* **Bottom mode**: tao's `always_on_bottom` places the window at `HWND_BOTTOM` and forces
  `hwndInsertAfter = HWND_BOTTOM` in every `WM_WINDOWPOSCHANGING`, which on its own would keep
  the window behind other apps even after Alt+Tab or a click. An out-of-context
  `SetWinEventHook` for `EVENT_SYSTEM_FOREGROUND` (no DLL, no injection; the callback runs on
  Slate's own UI thread) handles that:
  * when the widget or a note becomes the foreground window (click, Alt+Tab, taskbar), the
    widget and every bottom-pinned note are lifted: keep-below is cleared and the window is
    moved to `HWND_TOP` with `SWP_NOACTIVATE`;
  * when another application becomes foreground they return to `HWND_BOTTOM`. Slate's own
    windows (dashboard, quick add, dialogs) leave the layers as they are.
  The widget keeps its taskbar button; notes have none (`ITaskbarList::DeleteTab`, tao's
  `skip_taskbar`) but are ordinary app windows, so both appear in Alt+Tab.
* **Desktop mode**: an ordinary window, not pinned to the bottom (pinning hid notes as soon
  as another app was used: behind that app, or behind the desktop itself), plus:
  * `EVENT_SYSTEM_FOREGROUND`: when the desktop (`Progman` or `WorkerW` class) becomes the
    foreground window and no visible, non-minimised, non-cloaked application window overlaps
    the widget (which is the situation after Show desktop / Win+D, or after clicking an empty
    desktop), the widget is made temporarily topmost with `SWP_NOACTIVATE` so it is visible over
    the shown desktop. It never takes focus and, because nothing overlaps it, never obstructs
    anything. As soon as any other window becomes foreground, it drops back just under it.
  * `EVENT_SYSTEM_MINIMIZESTART` (own process only): if the system minimises the widget it is
    restored with `SW_SHOWNOACTIVATE`.
  * The hooks are removed when no window needs them any more (mode change, windows closed).
* **Normal mode**: ordinary window (no keep-below, no hook).
* Autostart never steals focus: the widget is created visible with `focused(false)`, which
  tao shows with `SW_SHOWNOACTIVATE`. Showing it from the tray, a shortcut, a second launch
  or the dashboard's switch button focuses it, which lifts it as above.

Known limitations (untested here, to verify on real Windows): behaviour with Windows 11
"Desktop peek" (hover at the taskbar corner) is unknown; the overlap test treats any visible
non-tool window intersecting the widget as covering it; virtual-desktop switching relies on
DWM cloaking being reported correctly.

### Linux X11 (KDE Plasma, GNOME, others)

EWMH hints via GTK (`platform/linux.rs`): `_NET_WM_STATE_BELOW` (keep-below),
`_NET_WM_STATE_SKIP_TASKBAR`, `_NET_WM_STATE_SKIP_PAGER`, and in Desktop mode "sticky"
(visible on all workspaces). Verified under Xvfb with openbox: the widget window carries
`_NET_WM_STATE_SKIP_TASKBAR, _NET_WM_STATE_SKIP_PAGER, _NET_WM_STATE_BELOW`.

`_NET_WM_WINDOW_TYPE_DESKTOP` was considered and rejected: KWin and Mutter treat such windows
as the desktop itself (no focus, no input in some setups, stacking with the real desktop
window, can break Plasma's own desktop). Keep-below windows may still be hidden by the window
manager's "Show desktop" action.

### Linux Wayland

`xdg-shell` has no keep-below, no global positioning and no "skip taskbar". A native Wayland
widget is therefore an ordinary window and the compositor decides where it appears (saved
positions may be ignored). This is reported as `normal-window`.

**KDE Plasma (Desktop mode)**: when all of the following hold, Slate sets `GDK_BACKEND=x11`
at the very start of `run()`:

* `XDG_SESSION_TYPE=wayland`, `XDG_CURRENT_DESKTOP` contains `KDE`,
* `DISPLAY` is set (XWayland is available),
* the user has not set `GDK_BACKEND` themselves,
* the stored widget mode is Desktop (read with a read-only SQLite connection that never
  creates, migrates or locks the database; a missing DB means the default, Desktop).

Timing: GTK reads `GDK_BACKEND` in `gtk::init()`, which tao calls when the event loop is
created inside `tauri::Builder::build()`. The variable is set before the builder is created and
while the process is still single-threaded (setting environment variables is not thread-safe).
KWin honours keep-below/skip-taskbar for XWayland clients, so the result is
`keep-below-xwayland`.

Trade-offs: XWayland windows can look slightly blurry with fractional scaling (unless
Plasma's "Apply scaling themselves" option for legacy apps is set), and global shortcuts still
do not work (see below). Changing the mode takes effect after restarting Slate (the backend is
chosen at process start). To force native Wayland, set `GDK_BACKEND=wayland` or choose Bottom
or Normal mode.

**Alternative without XWayland: KWin Window Rule.** System Settings > Window Management >
Window Rules > Add New: Window class (application) = `slate` (substring), Window title
= `Slate` (exact, so the main window is not matched); Arrangement & Access: Keep below = Force,
Skip taskbar = Force, Skip pager = Force, Skip switcher = Force. Then choose Bottom or Normal
mode in Slate so it stays native Wayland.

**GNOME Wayland**: no supported mechanism; normal window.

### Sticky notes

Each open note is its own undecorated window (`note-<id>`, no taskbar entry, resizable,
not transparent). Layering per note:

* **Always on top** set: topmost (`set_always_on_top(true)`, keep-below cleared). On native
  Wayland the compositor may ignore it, like keep-below.
* Otherwise the note gets **the widget's treatment for `settings.widget.desktopMode`**,
  re-applied when the mode changes:
  * Windows: Bottom = `HWND_BOTTOM`, lifted with the widget when Slate is switched to.
    Desktop = an ordinary window registered with the same hooks as the widget, so each note
    that nothing else overlaps is raised over the desktop on Show desktop (Win+D) and dropped
    back under the next window that becomes foreground. The widget and notes share one
    registry; the foreground hook is installed while any registered window is in Bottom or
    Desktop mode, the minimise hook while any is in Desktop mode. Untested here
    (type-checked only).
  * Linux X11 / XWayland: keep-below + skip taskbar/pager, sticky in Desktop mode (same
    hints as the widget). Native Wayland: ordinary window.
  * Normal mode: ordinary window.
* Positions are saved like the widget's (not on native Wayland).

## 2. System tray

| Platform | Status |
|---|---|
| Windows 10/11 | Notification-area icon (tray-icon crate); left click opens the main window, right click opens the menu. Untested here. |
| KDE Plasma (X11 and Wayland) | StatusNotifierItem via libayatana-appindicator; available. Click opens the menu (left-click events are not delivered by appindicator, so "Open Slate" is the first menu item). Untested here on Plasma. |
| GNOME | Only with the AppIndicator/KStatusNotifierItem extension. Without it no tray is shown. |
| Under Xvfb (no SNI host) | Detected as unavailable (verified). |

Detection on Linux: after creating the icon Slate asks D-Bus whether
`org.kde.StatusNotifierWatcher` has an owner. Without a watcher the icon is never displayed,
so `trayAvailable` is false. Then:

* the widget is always shown at start;
* hiding the widget is refused unless the main window is open (`set_widget_visible(false)`
  returns `{code: "unsupported"}` with an explanation); closing the widget with Alt+F4 exits
  Slate like closing the only window of any application;
* closing the main window while the widget is hidden shows the widget again;
* launching Slate again shows the widget and the main window (single instance).

## 3. Global shortcuts

| Platform | Status |
|---|---|
| Windows | `RegisterHotKey` via tauri-plugin-global-shortcut. Conflicts ("already registered by another application") are reported per shortcut with a readable message; nothing is overridden. Untested here. |
| X11 | `XGrabKey`. Verified registering Ctrl+Alt+N/S/W under Xvfb. |
| Wayland (any compositor, also with XWayland) | Reported as unsupported: key grabs through XWayland only see keys while an X11 window has focus. The plugin is not even initialised. |

On Wayland, bind the commands in the desktop instead: KDE Plasma 6: System Settings >
Keyboard > Shortcuts > Add New > Command or Script, with `slate --quick-add`, `slate --open`
or `slate --toggle-widget` (GNOME: Settings > Keyboard > Custom Shortcuts). The running
instance receives the flags through the single-instance plugin (verified under Xvfb for
`--open`, `--quick-add`, `--toggle-widget`).

Accelerators must contain Ctrl, Alt or Super (or be a function key) so ordinary typing is
never captured. `test_shortcut` registers and immediately releases a combination without
saving it.

## 4. Autostart

tauri-plugin-autostart with the argument `--autostart`:

* Windows: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (per user, no admin).
* Linux: `~/.config/autostart/<name>.desktop` (XDG autostart; the AppImage path is used when
  running from an AppImage).

The registration is synchronised with `settings.general.launchOnStartup` at every start and on
change. If the OS refuses, `update_settings` returns `{code: "autostart"}` and the stored
setting is reverted to the old value. An autostart launch shows only the widget and tray: no
main window, no focus stealing (also in database recovery mode).

## 5. Other behaviour

* **Data location**: `app_data_dir()` = `%APPDATA%\app.slate.desktop` (Windows) or
  `$XDG_DATA_HOME/app.slate.desktop` (`~/.local/share/...`). Database `slate.sqlite3`, backups
  in `backups/`, logs in `logs/slate.log` (1 MB, one rotated file).
* **Recovery mode**: if the database cannot be opened (corrupt, newer schema, permissions)
  the file is left untouched (verified with a garbage file: unchanged checksum, no WAL/SHM
  created) and every data command returns `{code: "unavailable"}`. The main window opens on the
  Settings view (except for autostart launches). Restoring a backup moves the broken file
  aside as `slate.sqlite3.broken-<timestamp>` (never deleted) and copies the validated backup
  into place via a temporary file and rename.
* **Window positions** are saved 600 ms after the last move/resize (one timer thread, no
  polling), in physical pixels with the monitor name and scale factor. On restore the top edge
  of the window must be on a connected monitor; otherwise the default placement is used (top
  right of the primary monitor's work area for the widget, centred on the monitor under the
  cursor for the main window). A DPI change of the same monitor keeps the logical size.
  Positions are not saved on native Wayland (no global coordinates).
* **Scheduler**: event-driven; sleeps until the next due instant reported by the core, capped
  at 5 minutes so that system sleep/resume and wall-clock or timezone changes are noticed
  (monotonic waits do not advance during suspend).
