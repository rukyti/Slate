<p align="center"><img src="docs/images/slate-icon.png" width="96" alt="Slate icon"></p>

# Slate

Slate is a small to-do app that sits on your desktop like a sticky note. It's for tasks that repeat daily, weekly or monthly. You tick things off during the day. When the day (or week, or month) ends, it keeps a record of what got done, skipped or missed.

I built it because I wanted something simpler than a full planner: a sticky note I can glance at, plus a dashboard for checking how I'm doing.

It runs on **Windows 11** and **Linux**. Linux testing so far has mostly been on Arch with KDE Plasma. Everything stays on your computer: no account, no cloud, no internet needed.

<p align="center">
  <img src="docs/images/widget.png" height="320" alt="The sticky widget">
  &nbsp;
  <img src="docs/images/dashboard.png" height="320" alt="The dashboard">
</p>

## What it does

- **Sticky widget** on your desktop showing today's, this week's and this month's tasks. The task list folds away, and there's space underneath to jot things down.
- **Dashboard** with stats, history, a calendar, your weekly schedule and settings. The overview shows what's coming up over the next week. One button switches between the sticky and the dashboard.
- **Recurring tasks**: daily, weekly or monthly, plus one-off tasks with due dates.
- **Delay or skip** a task without it counting as missed.
- **Weekly schedule**: add commitments like work shifts, and Slate warns you if a deadline clashes with one. One-off events (an exam, say) can be added by just typing the date, like "16th". Each event can have its own colour.
- **Quick add** from anywhere with `Ctrl + Alt + N`.
- **Extra notes** if you want more than one sticky. Each has today's tasks folded at the top. You open them from the dashboard or the tray, and can archive or delete them from the Notes page.
- **Appearance**: note colour, note style, high contrast, and zoom with `Ctrl +` / `Ctrl -`.
- **Backups and export** (JSON / CSV), all local.

## Download and install

Grab the latest version from the **Releases** page.

### Windows

1. Download `Slate_<version>_x64-setup.exe`.
2. Run it. It installs just for your user and doesn't need admin rights.
3. Windows will probably say *"Windows protected your PC"*. That's because the app isn't code-signed (signing certificates cost money). Click **More info → Run anyway**.

If you'd rather not install anything, there's also `Slate_<version>_x64-portable.zip`. Unzip it and run `slate.exe`.

Slate needs the Microsoft WebView2 runtime. It's already on Windows 11, and the installer gets it for you if it's missing.

### Linux

**AppImage** (works on most distros):

```sh
chmod +x Slate_<version>_amd64.AppImage
./Slate_<version>_amd64.AppImage
```

**Debian / Ubuntu:**

```sh
sudo apt install ./Slate_<version>_amd64.deb
```

**Arch:** there's a PKGBUILD in `packaging/arch/`.

You need WebKitGTK 4.1 and GTK 3, which most desktops already have. For the tray icon you also need `libayatana-appindicator`. KDE has a tray built in; GNOME needs the AppIndicator extension.

More detail, including how to uninstall, is in [docs/INSTALL.md](docs/INSTALL.md).

## How to use it

<p align="center"><img src="docs/images/adding-a-task.png" width="720" alt="Adding a task"></p>

There are three ways to add a task: the **+** on the sticky, `Ctrl + Alt + N` from anywhere, or **New task** in the dashboard. Each task is daily, weekly or monthly.

When a task's period starts, it shows up on the widget as open. You can then tick it, skip it or delay it. If it's still open when the period ends, it counts as missed.

<p align="center"><img src="docs/images/task-lifecycle.png" width="720" alt="Life of a task"></p>

The day resets at a time you choose (Settings → *New day starts at*), so late nights still count as the same day.

<p align="center"><img src="docs/images/daily-flow.png" width="720" alt="A day with Slate"></p>

Default shortcuts (you can change them in Settings):

| Shortcut | What it does |
|---|---|
| `Ctrl + Alt + N` | Quick add a task |
| `Ctrl + Alt + S` | Open Slate |
| `Ctrl + Alt + W` | Show or hide the widget |

Every window zooms with `Ctrl +` / `Ctrl -` / `Ctrl 0` (or Ctrl + scroll), and Settings has a text size and a high contrast option. Everything can be reached with the keyboard: on a task row, Space ticks it, Enter edits, Alt+Up/Down reorders and Shift+F10 opens the menu. Slate also follows the OS reduced-motion and contrast settings.

## How it's built

<p align="center"><img src="docs/images/architecture.png" width="720" alt="How Slate fits together"></p>

Slate is a [Tauri 2](https://tauri.app) app: a Rust backend and a web frontend, shipped as one small native program. There's no server. Everything runs locally and saves to a single SQLite file.

- **Rust** handles:
  - the database and the recurring task logic
  - stats
  - the tray icon, global shortcuts and notifications
  - the window tricks that keep the widget on the desktop layer
- **Svelte 5 + TypeScript** is the UI. One bundle covers every window; the window's name decides whether it shows the widget, the dashboard, quick add or a note.
- **SQLite** (through `rusqlite`) stores everything in one file.

### Folder layout

```
crates/slate-core/   The "brain". Plain Rust, no UI: database, migrations,
                     recurring engine, stats, schedule, notes, backups/export.
                     Most of the tests live here.
src-tauri/           The desktop shell: windows, tray, shortcuts, notifications,
                     autostart, and the commands the UI calls.
src/                 The Svelte frontend.
  features/widget/     the sticky widget
  features/dashboard/  the dashboard (overview, sidebar, title bar)
  features/...         schedule, history, settings, notes, quick add
  services/api.ts      every call from the UI to Rust goes through here
  types/bindings/      TypeScript types generated from the Rust structs
tests/frontend/      Frontend tests (Vitest)
docs/                Extra notes: data, platform quirks, recurrence rules, etc.
packaging/           Linux .desktop file, Arch PKGBUILD, Windows installer bits
```

The Rust structs in `crates/slate-core/src/models.rs` are the shared contract between the backend and the UI. If you change one, run `npm run bindings` to regenerate the TypeScript types. There's more on how it all fits together in [ARCHITECTURE.md](ARCHITECTURE.md).

### Where your data lives

- Windows: `%APPDATA%\app.slate.desktop\`
- Linux: `~/.local/share/app.slate.desktop/`

It's a normal SQLite file (`slate.sqlite3`) and it is **not encrypted**. Backups go in a `backups` folder next to it.

Slate never goes online: no telemetry, no update checks, no account. Your data only leaves the folder if you export it, or if that folder is synced by something else (OneDrive and the like). Logs never contain task text. Notifications do show task titles, so your OS notification history might keep them.

## Building it yourself

You need:

- **Rust** (stable)
- **Node.js 20+**
- the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS. On Linux that's mostly the WebKitGTK dev packages.

```sh
npm install           # frontend dependencies
npx tauri dev         # run it with hot reload
npx tauri build       # build installers into target/release/bundle/
```

Running the tests:

```sh
cargo test --workspace   # Rust tests
npm test                 # frontend tests
npm run check            # Svelte / TypeScript type check
```

## Known issues / to do

- Installers aren't code-signed yet, so Windows shows the SmartScreen warning.
- It uses more memory than I'd like (roughly 120 MB), mostly because of the webview.
- On native Wayland (not XWayland), the widget can't stay pinned behind other windows. Slate falls back to XWayland on KDE to get around it.

## Licence

MIT. See [LICENSE](LICENSE).
