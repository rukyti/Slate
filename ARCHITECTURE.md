# Slate architecture

Slate is a Tauri 2 application. A Rust process owns all state and scheduling, and one small
Svelte 5 frontend bundle renders three kinds of windows inside the system WebView: WebView2
on Windows, WebKitGTK on Linux. This document covers how the pieces fit together and why.

Topic documents (owned by the feature areas):
[docs/RECURRENCE.md](docs/RECURRENCE.md) (scheduling rules),
[docs/STATISTICS.md](docs/STATISTICS.md) (metric definitions),
[docs/DATA.md](docs/DATA.md) (schema, backups, import/export),
[docs/PLATFORM.md](docs/PLATFORM.md) (desktop-layer, tray, shortcuts per OS/session),
[docs/SECURITY.md](docs/SECURITY.md), [docs/PRIVACY.md](docs/PRIVACY.md),
[docs/PERFORMANCE.md](docs/PERFORMANCE.md).

## Workspace layout

```
Cargo.toml                 Cargo workspace (members: crates/slate-core, src-tauri)
crates/slate-core/         pure Rust core: no GUI, no Tauri, no WebView
  src/db/                  connection, pragmas, versioned migrations, settings, window positions, categories
  src/engine/              task definitions, schedule revisions, occurrence generation
                           (recurrence.rs is pure date math), actions, reconcile, widget view, notifications
  src/queries/             read-only: statistics, library, calendar, task detail
  src/data/                backups (SQLite online backup API), restore, JSON/CSV export, JSON import
  src/models.rs            the Rust <-> TypeScript contract (serde + ts-rs)
src-tauri/                 desktop shell (the `slate` binary)
  src/                     commands, scheduler thread, tray, global shortcuts, notifications,
                           autostart, window lifecycle, platform integration (platform/windows, platform/linux)
  capabilities/            Tauri permission sets for the frontend
  icons/                   generated from packaging/icon/*.svg (scripts/gen-icons.sh)
  tauri.conf.json          app + bundle configuration
src/                       Svelte 5 + TypeScript frontend (one Vite bundle)
  main.ts                  picks the app by window label: widget | master | quickadd
  features/                widget, dashboard (master window), tasks, quickadd, ...
  services/api.ts          typed wrappers over every Tauri command
  types/bindings/          TypeScript types generated from models.rs (do not edit)
tests/                     frontend tests (Vitest + Testing Library)
packaging/                 icon sources, NSIS hooks, WebView2 variants, Linux desktop entry, Arch PKGBUILD
scripts/                   gen-bindings.sh, gen-icons.sh, gen-licenses.sh, measure-perf.{sh,ps1}
.github/workflows/         ci.yml (lint/test on Linux + Windows), release.yml (bundles)
```

### Why a separate core crate

All the logic that can be wrong in subtle ways lives in `slate-core`: recurrence, period
boundaries, DST, reconciliation, statistics and backups. The crate depends on neither Tauri
nor GTK/WebView2, which gives us:

- **Fast, deterministic tests.** `cargo test -p slate-core` builds in seconds without system
  GUI libraries, and the injectable `Clock` lets tests move through DST changes, month ends
  and long periods of inactivity.
- **A narrow surface.** The shell is mostly glue (commands, windows, OS integration), so
  platform code stays isolated and replaceable.
- **CI on any runner.** Core tests do not need WebKitGTK or a display.

## Runtime overview

```
 ┌──────────── WebView (one bundle, 1-3 windows) ────────────┐
 │  widget  |  master (on demand)  |  quickadd (on demand)    │
 │  Svelte components -> src/services/api.ts                  │
 └──────────────┬──────────────────────────────▲──────────────┘
      invoke("snake_case_command", args)        │  event "slate://changed" {revision, scopes}
 ┌──────────────▼──────────────────────────────┴──────────────┐
 │ src-tauri: #[tauri::command] handlers (validate input)     │
 │   -> Mutex<Store> -> slate-core -> SQLite (WAL mode)         │
 │ scheduler thread  · tray · shortcuts · notifications        │
 │ autostart · window/platform integration                    │
 └────────────────────────────────────────────────────────────┘
```

### Data flow

1. A component calls a function in `src/services/api.ts`. Each function maps one-to-one to a
   `#[tauri::command]` with the same snake_case name, and its argument and return types come
   from `src/types/bindings` (generated from `models.rs` by ts-rs via `npm run bindings`). A
   contract change is therefore a compile error on both sides rather than a runtime surprise.
2. The command handler validates the input in Rust (lengths, enums, date ranges) and locks the
   single `Store` (`Mutex`). It then calls into `slate-core`, which runs parameterised SQL
   inside a transaction.
3. After any mutation the shell emits **`slate://changed`** with a monotonically increasing
   `revision` and the affected `scopes` (`tasks`, `occurrences`, `settings`, `categories`,
   `data`, `day`). Every open window re-fetches only the views those scopes affect and ignores
   stale revisions. The UI has no polling and no timers; it changes only in response to events.
4. The frontend never sees SQL, file paths it did not ask for, or the filesystem. Native
   dialogs, such as choosing an export file, open from Rust or the dialog plugin, and Rust
   performs the I/O.

### Scheduler: event-driven, not polling

A dedicated thread asks the core for `next_wakeup()`: the earliest of the next period
boundary (daily reset, week start, month start), a pending reminder, or a deadline. It then
sleeps until that instant, capped at **5 minutes**. When it wakes it runs `reconcile`, which
creates missing occurrences, marks missed ones and dispatches due notifications idempotently.
It broadcasts `slate://changed` only if something changed.

The 5-minute cap is the only periodic wake-up. It exists because a monotonic sleep does not
notice system suspend, manual clock changes or time-zone changes. On wake, reconcile compares
wall-clock time with what it expected and catches up. Reconcile is idempotent and enforced
by database uniqueness constraints, so extra wake-ups cannot duplicate occurrences. A wake-up
that finds nothing to do costs one indexed query.

### Window lifecycle

- **widget**: created at startup and kept for the app's lifetime (hide/show rather than
  destroy). It does not take focus at startup, its position and size are persisted with a
  debounce, and it is restored onto a visible monitor if its saved monitor is gone. Desktop
  placement is platform-specific (see [docs/PLATFORM.md](docs/PLATFORM.md)).
- **master**: created on demand (tray, shortcut, widget button) and **destroyed on close**,
  so its WebView memory is released. Closing it leaves the widget and tray running.
- **quickadd**: a small focused input created by the global shortcut or tray and destroyed
  once it is saved or cancelled.
- All windows load the same bundle, and `main.ts` mounts the matching app from the window
  label. `tauri.conf.json` declares no windows (`app.windows: []`); Rust creates them all.
- A single-instance plugin focuses the running instance instead of starting a second one.
  Exit from the tray terminates all Slate processes, including the WebView helpers.

### Generated TypeScript types

`models.rs` structs derive `ts_rs::TS`. `scripts/gen-bindings.sh` runs the export test and
writes `src/types/bindings/*.ts`, mapping `i64` to `number` because ids and counters stay
below 2^53. CI regenerates the bindings and fails if they differ from the committed files.

## Security model (summary)

Full details are in [docs/SECURITY.md](docs/SECURITY.md).

- The WebView loads only bundled assets. The CSP is
  `default-src 'self'; script-src 'self'; connect-src ipc: http://ipc.localhost; object-src 'none'; …`,
  so there is no remote content, no inline script and no eval. `freezePrototype` is on.
- **Minimal capabilities**: the frontend can listen to events and move, resize, close, hide
  or focus its own window. It has **no** `fs`, `shell`, `opener`, `http` or process
  permissions. Everything else goes through Slate's own validated commands.
- Input is validated in Rust, SQL is parameterised, and user text is rendered as plain text
  only (no `{@html}`). CSV export neutralises formula injection, and logs never contain task
  titles or notes.
- The SQLite database is not encrypted; it is protected only by the user's OS account.

## Packaging

- `tauri.conf.json → bundle`: NSIS (per-user, `currentUser`, no admin), MSI (WiX, per-machine),
  deb, rpm, AppImage. WebView2 uses `downloadBootstrapper` by default (prefers the system
  runtime). `packaging/windows/tauri.offline.conf.json` and `tauri.fixed-runtime.conf.json` are
  merged with `--config` for offline variants.
- `packaging/windows/hooks.nsh`: makes the desktop shortcut opt-in, and on uninstall removes
  the HKCU autostart value and Task Manager's StartupApproved state. User data is removed only
  if the user ticks Tauri's "Delete the application data" box.
- `packaging/linux/`: desktop entry (and the Handlebars template Tauri uses for deb/rpm).
  `packaging/arch/PKGBUILD` builds from source.
- Release builds use `opt-level = "s"`, LTO, `codegen-units = 1`, `panic = "abort"` and
  `strip`, to keep binaries small. Installers are **not code-signed**.

## Dependency policy

The dependency tree is kept small. Heavy additions (UI kits, chart libraries, ORMs,
async runtimes beyond what Tauri brings) need a note here explaining why.
Current notable choices:

| Dependency | Why |
|---|---|
| `rusqlite` (bundled SQLite) | One known SQLite version on every platform, with the online backup API. No ORM. |
| `chrono`, `chrono-tz`, `iana-time-zone` | Correct local-time and DST handling for scheduling. |
| `ts-rs` | Generated TS types keep the IPC contract honest. |
| Tauri plugins: single-instance, global-shortcut, notification, autostart, dialog, opener | Native OS integration without our own platform code. `opener` is used from Rust only (open data folder); the frontend has no opener permission. |
| `svelte` (compiled away) | Small runtime, no virtual DOM, and reactive updates touch only the affected nodes. |

Charts are plain SVG/CSS, and there are no web fonts (system UI fonts only).
