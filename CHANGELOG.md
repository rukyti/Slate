# Changelog

All notable changes to Slate are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.4] - 2026-12-20

### Fixed

- The main sticky shows your latest note instead of an empty page when it has no text
  of its own.
- Notes and the sticky behave like ordinary windows in Desktop layer placement, so Alt+Tab
  and clicking away work as expected (Windows).
- A note no longer closes when its last edit couldn't be saved, and quitting waits for
  open notes to save.
- A note can't be open in two places at once, and a slow reload no longer brings back
  older text.
- Changing a setting in one window no longer undoes a change made in another.
- The sticky can be minimised from its taskbar button again, and notes shown over the
  desktop drop back once you open the dashboard (Windows).
- Un-completing or un-skipping a past task keeps it pending until the end of the day
  instead of marking it missed.
- Changing the due time of a delayed task keeps the delay.
- Import rejects schedules that don't fit their section.
- Settings that can't be read are kept aside instead of being lost.
- An overdue reminder fires again after a task is delayed and becomes overdue again.
- The Overview follows the day change when left open overnight.
- Import errors no longer write task text to the log.

### Changed

- The sticky's task list loads faster on large histories (new database index).
- Docs trimmed and the unused pixel-texture setting removed.

## [0.1.3] - 2026-12-16

### Fixed

- Minimising the dashboard no longer makes it disappear; it stays on the taskbar.
  The "Minimise to tray" setting is gone (closing still sends Slate to the tray).
- Opening Slate again while it's running brings back what was open instead of also
  popping up the sticky next to the dashboard.
- New notes open on top instead of under the dashboard.
- Notes and the sticky stay on screen when you click another app, instead of dropping out
  of sight behind everything (Windows, Desktop layer placement).
- Errors inside a window are written to Slate's log file.

## [0.1.2] - 2026-12-15

### Added

- One-off events on a date: type "16", "16th", "16 dec" or "tomorrow" in Add event.
- Every sticky has a task section that folds away; the main sticky has its own note text.
- Overview "Coming up": today and the next six days with their events and tasks.
- Settings > Sticky notes: note colour, note style and high contrast.
- Event colours, Ctrl +/-/0 zoom and other accessibility improvements.

### Changed

- The schedule week fits the window; the dashboard opens at about 80% of the screen.
- Overnight events carry into the next day. "Add shift" is now "Add event".
- Notes can be deleted from the dashboard without archiving first.
- One line-icon set; a dashboard icon for opening the dashboard.

### Fixed

- Alt+Tab, the taskbar and clicks bring the sticky and notes to the front on Windows.

## [0.1.0] - Unreleased

### Added

- Desktop widget with Today / This week / This month sections, progress, tick-to-complete,
  undo, reordering and context actions (edit, delay, skip, priority, duplicate, archive, delete).
- Recurring task engine: definitions separate from occurrences; daily, weekly (specific
  weekdays) and monthly (day of month, last day) schedules; configurable daily reset time;
  reconciliation after sleep, shutdown, DST and time-zone changes; no duplicate occurrences.
- Occurrence history: completed (on time / late), missed, skipped (with reason), delayed (with
  delay history), overdue, archived.
- Master window: overview statistics and streaks, task library with search, filters and
  detail panel, calendar, archive, settings.
- System tray menu, configurable global shortcuts, quick-add window.
- Optional native notifications (reminders, deadlines, daily summary, quiet hours).
- "Launch Slate when I sign in" (Windows per-user Run key, Linux XDG autostart).
- Automatic daily local backups with retention, manual backup and restore, JSON/CSV export,
  JSON import.
- Themes, light/dark/system, opacity, compact spacing, reduced motion.
- Packaging: Windows NSIS installer (per-user, no admin, opt-in desktop shortcut,
  internet-assisted WebView2, offline variant), MSI, Linux AppImage, .deb, .rpm, Arch PKGBUILD;
  app and tray icons.
- CI (fmt, clippy, core tests, frontend checks/tests/build on Linux and Windows) and release
  workflow producing unsigned bundles.
- Due dates on any task; tasks due weeks ahead show in the monthly section.
- Weekly schedule of commitments (e.g. work shifts) with reusable weekly templates, and
  warnings when a task deadline clashes with a commitment.
- Two modes with one-click switching: the sticky widget (styled like a desktop sticky note,
  with a taskbar button) and the dashboard (overview, schedule, tasks, notes, history,
  calendar, settings).
- Free-form notes, each in its own small window, with a notes library (search, archive,
  restore) in the dashboard.
- New app icon.
- Performance measurement scripts for Linux and Windows; documentation (README, architecture,
  install, privacy, security, performance, third-party licences).

[0.1.0]: #
