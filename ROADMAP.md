# Roadmap

Slate should stay small, and every addition has to justify its cost in size, idle resources
and complexity. Items here are intentions, not promises.

## 0.1.0: first usable release (in progress)

- Desktop widget (daily / weekly / monthly), quick add, context actions, undo
- Recurring engine with history (completed, missed, skipped, delayed, overdue, archived),
  configurable daily reset, DST- and sleep-safe reconciliation
- Master window: overview statistics, library, calendar, archive, settings
- Tray, global shortcuts, optional notifications, autostart
- Local backups, restore, JSON/CSV export, JSON import
- Packaging: Windows NSIS (per-user) and MSI, Linux AppImage, .deb, Arch PKGBUILD
- CI on Linux and Windows; performance measurement scripts and first real measurements

## Next (0.2.x)

- Record real performance numbers on Windows 11 and on KDE Plasma 6 (X11 and Wayland) and fix
  any target misses
- Code signing for Windows installers once a certificate is available (and document
  SmartScreen reputation)
- Publish the repository; replace the PKGBUILD source placeholder; consider an AUR package
- Monochrome / symbolic tray icon variant (`packaging/icon/tray-mono.svg`) that follows the
  panel theme
- Accessibility pass: screen reader labels, full keyboard navigation in the master window,
  high-contrast theme
- Translations: the UI strings and the NSIS installer languages

## Later / under consideration

- KDE Plasma integration beyond window rules (e.g. a KWin script or layer-shell support if
  WebKitGTK/Tauri expose it) for real desktop-layer placement on Wayland
- Flatpak (requires care with autostart, tray and global shortcuts portals)
- Optional in-app update notification (opt-in, off by default, no other network use)
- ARM64 builds (Windows on ARM, aarch64 Linux)

## Explicitly out of scope

- Cloud sync, accounts, collaboration or sharing
- Telemetry or analytics of any kind
- Becoming a full project manager (sub-tasks, boards, Gantt charts)
- Bundling a browser engine (Electron/Chromium)
