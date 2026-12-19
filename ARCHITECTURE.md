# How Slate is put together

Slate is a Tauri 2 app. One Rust process owns all the state and scheduling, and one Svelte 5
bundle draws every window inside the system webview (WebView2 on Windows, WebKitGTK on Linux).

More detail lives in `docs/`: [RECURRENCE](docs/RECURRENCE.md) (scheduling rules),
[STATISTICS](docs/STATISTICS.md), [DATA](docs/DATA.md) (backups, import/export),
[PLATFORM](docs/PLATFORM.md) (desktop layer, tray, shortcuts), [SECURITY](docs/SECURITY.md)
and [PERFORMANCE](docs/PERFORMANCE.md).

## Layout

```
crates/slate-core/   plain Rust, no GUI
  src/db/              connection, migrations, settings, window positions
  src/engine/          tasks, schedule revisions, occurrences, reconcile, widget view, reminders
  src/queries/         read-only: stats, library, calendar, task detail
  src/schedule/        weekly commitments, templates, one-off events, deadline conflicts
  src/data/            backups, restore, JSON/CSV export, JSON import
  src/models.rs        the Rust <-> TypeScript contract (serde + ts-rs)
src-tauri/           the `slate` binary: commands, scheduler, tray, shortcuts,
                     notifications, autostart, windows, platform code
src/                 Svelte frontend; main.ts picks the app from the window label
tests/frontend/      Vitest tests
packaging/           icon sources, NSIS hooks, WebView2 variants, .desktop, PKGBUILD
scripts/             gen-bindings, gen-icons, gen-licenses, measure-perf
```

Everything that can be subtly wrong (dates, DST, reconcile, stats, backups) is in
`slate-core`. It doesn't depend on Tauri or a webview, so `cargo test -p slate-core` is quick,
runs anywhere, and a fake `Clock` lets tests walk through DST changes and month ends.

## How a change flows

1. A component calls a function in `src/services/api.ts`. Each maps to a `#[tauri::command]`
   with the same name, typed from `src/types/bindings` (generated from `models.rs` with
   `npm run bindings`; CI fails if they're out of date).
2. The command validates the input, locks the single `Store` and calls into `slate-core`,
   which runs parameterised SQL in a transaction.
3. After any change the shell emits `slate://changed` with a revision number and the affected
   scopes (`tasks`, `occurrences`, `settings`, `notes`, ...). Open windows re-fetch just those
   views. The UI never polls.

The frontend never sees SQL or the filesystem. File dialogs and file I/O happen in Rust.

## Scheduler

A thread asks the core for `next_wakeup()` (next day/week/month boundary, reminder or
deadline) and sleeps until then, capped at 5 minutes. The cap is there because a sleeping
thread doesn't notice suspend, clock changes or time zone changes. On waking it runs
`reconcile`, which creates missing occurrences, marks missed ones and sends due reminders.
Reconcile is idempotent and backed by unique keys, so extra wake-ups are harmless.

## Windows

- **widget** (the main sticky): created at start and kept, shown and hidden rather than
  destroyed. Never takes focus on start. Its position is saved and put back on a visible
  monitor.
- **master** (the dashboard): created on demand and destroyed on close to free its memory.
- **quickadd**: a small input, destroyed once saved or cancelled.
- **`note-<id>`**: one per open sticky note.

Rust creates every window (`tauri.conf.json` declares none). A single-instance plugin hands a
second launch over to the running one.

## Sticky notes

Notes are rows in the `notes` table (HTML content, derived plain text, colour, always on top,
open, archived, `tasks_open`). Positions go in `window_positions` under `note-<id>`. Content is
capped at 200 KB and limited to a small HTML subset (`div p br b strong i em u s strike ul ol
li span`, plus `data-checked` on `li` and `class="checklist"` on `ul`). It's sanitised in
`src/features/notes/sanitize.ts` before saving and showing, and again in Rust on save. The
title is the first non-empty line.

The main sticky's text is an ordinary note too (`settings.widget.noteId`), created the first
time you type in it, so search, backups and the Notes page cover it. Every sticky shares the
same layout: a title bar in the note colour, today's tasks folded underneath, then the text.

## Weekly schedule

Weeks are keyed by their ISO Monday. A week resolves to its own customised copy if there is
one, otherwise the default template, otherwise nothing. A customised week with no blocks is a
deliberate week off. Blocks are plain calendar times ("Fri 07:00-15:00"), independent of the
day reset, and an end before the start runs past midnight. One-off events (`schedule_events`)
sit on a date on top of whatever the week resolves to.

`check_deadline` compares a deadline with the blocks on that day and the day before:
`overlaps` (inside a block), `tight` (a block ends within an hour before or starts within an
hour after), or `same_day`. Messages never include task text.

## Security in short

No remote content, a strict CSP, no inline scripts, and minimal window capabilities: no fs,
shell, opener or HTTP access from the frontend. Input is validated in Rust, SQL is
parameterised, CSV export guards against formulas, and logs never contain task text. The
database isn't encrypted. Details in [docs/SECURITY.md](docs/SECURITY.md).

## Packaging

NSIS (per user, no admin), MSI (per machine), deb, AppImage, and a PKGBUILD in
`packaging/arch/`. `packaging/windows/hooks.nsh` makes the desktop shortcut optional and
cleans up the autostart entry on uninstall. Release builds use `opt-level = "s"`, LTO, one
codegen unit, `panic = "abort"` and strip. Installers aren't signed.

## Dependencies

I keep the tree small. Anything heavy (UI kits, chart libraries, ORMs, extra async runtimes)
needs a good reason.

| Dependency | Why |
|---|---|
| `rusqlite` (bundled SQLite) | same SQLite everywhere, online backup API, no ORM |
| `chrono`, `chrono-tz`, `iana-time-zone` | local time and DST done properly |
| `ts-rs` | generated TS types keep the IPC contract honest |
| Tauri plugins: single-instance, global-shortcut, notification, autostart, dialog, opener | OS integration without my own platform code; `opener` is Rust-only |
| `svelte` | compiles away, small runtime |

Charts are plain SVG/CSS. The only bundled font is DotGothic16, for numbers and dates.
