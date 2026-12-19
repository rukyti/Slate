# Platform notes

How the desktop shell (`src-tauri/src`) behaves on Windows and Linux. Platform code lives in
`src-tauri/src/platform/windows.rs` and `platform/linux.rs`.

## Widget placement

Settings has three modes (`settings.widget.desktopMode`). `platform_info` reports what the
current system actually got in `widgetLayerEffective`.

| Mode | Windows | Linux X11 | KDE Wayland | GNOME Wayland |
|---|---|---|---|---|
| Desktop layer | ordinary window, comes back over the desktop on Show desktop | keep-below, sticky, no taskbar/pager | keep-below via XWayland | normal window |
| Keep below | pinned to the bottom | keep-below, no taskbar/pager | normal window | normal window |
| Normal window | normal window | normal window | normal window | normal window |

None of these is a real desktop-layer window. Reparenting into `WorkerW`/`Progman` on Windows
relies on undocumented Explorer internals (changed in 24H2), and `_NET_WM_WINDOW_TYPE_DESKTOP`
on Linux can break Plasma's own desktop, so I don't use either.

### Windows

- **Desktop layer**: an ordinary window. An out-of-context `SetWinEventHook` (no DLL, runs on
  Slate's UI thread) watches `EVENT_SYSTEM_FOREGROUND`. When the desktop becomes foreground
  (Show desktop / Win+D, or clicking an empty desktop) and no app window overlaps the widget,
  it's made briefly topmost without taking focus. As soon as another window comes to the front
  it drops back under it. If the system minimises it, it's restored with `SW_SHOWNOACTIVATE`.
- **Keep below**: pinned to `HWND_BOTTOM`. When the widget or a note becomes foreground (click,
  Alt+Tab, taskbar) they're lifted to the top without activation, and go back to the bottom
  when another app takes over.
- The hooks go away when no window needs them, and autostart never steals focus.

### Linux X11

EWMH hints through GTK: `_NET_WM_STATE_BELOW`, `SKIP_TASKBAR`, `SKIP_PAGER`, and "sticky"
(all workspaces) in Desktop mode. The window manager's own Show desktop may still hide it.

### Linux Wayland

`xdg-shell` has no keep-below, no global positioning and no skip-taskbar, so a native Wayland
widget is a normal window and saved positions may be ignored.

On KDE Plasma in Desktop mode Slate sets `GDK_BACKEND=x11` at the very start of `run()`, so it
runs under XWayland where KWin honours keep-below. It skips this if you've set `GDK_BACKEND`
yourself or there's no `DISPLAY`. Changing the mode needs a restart, and XWayland can look a
bit blurry with fractional scaling.

To stay native Wayland, use Keep below or Normal and add a KWin window rule instead: class
`slate`, title `Slate` (exact), with Keep below, Skip taskbar, Skip pager and Skip switcher all
set to Force.

### Notes

Each open note is its own undecorated window (`note-<id>`). With "Always on top" it's topmost;
otherwise it gets the same treatment as the widget for the current mode, re-applied when the
mode changes. On Windows the widget and notes share one registry for the hooks.

## Tray

- **Windows**: notification-area icon. Left click opens the main window, right click the menu.
- **KDE Plasma**: StatusNotifierItem via libayatana-appindicator. Left clicks aren't delivered,
  so "Open Slate" is the first menu item.
- **GNOME**: only with the AppIndicator extension.

Without a tray host (no `org.kde.StatusNotifierWatcher` on D-Bus) the widget is always shown
and can't be hidden unless the dashboard is open.

## Global shortcuts

Windows uses `RegisterHotKey`, X11 uses `XGrabKey`. Conflicts are reported per shortcut and
nothing gets overridden. Accelerators need Ctrl, Alt or Super (or a function key).

On Wayland global shortcuts aren't supported (XWayland grabs only see keys while an X11 window
has focus), so the plugin isn't started. Bind these in your desktop's shortcut settings
instead; the running instance picks them up:

```
slate --quick-add
slate --open
slate --toggle-widget
```

## Autostart

tauri-plugin-autostart with `--autostart`: the `HKCU\...\Run` key on Windows,
`~/.config/autostart/` on Linux (pointing at the AppImage when run from one). It's synced with
the setting at every start. An autostart launch shows only the widget and tray.

## Other bits

- **Logs**: `logs/slate.log` in the data folder (1 MB, one rotated file).
- **Recovery mode**: if the database can't be opened, the file is left alone and data commands
  return `unavailable`. The dashboard opens on Settings so you can restore a backup. The broken
  file is kept as `slate.sqlite3.broken-<timestamp>`.
- **Window positions** are saved per monitor; if that monitor is gone the default spot is used.
- **WebKitGTK**: Slate sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` by default because it roughly
  halves memory. `SLATE_WEBKIT_GPU=1` turns it back on.
