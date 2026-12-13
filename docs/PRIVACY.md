# Privacy

Slate is a local, single-user application. In short: **your tasks never leave your
computer unless you export them yourself.**

## What Slate does not do

- No telemetry, analytics, usage statistics, crash reporting or "phone home" of any kind.
- No accounts, sign-in, licence checks, ads or subscriptions.
- No cloud sync and no remote database.
- No network connections during normal operation. The WebView's Content Security Policy
  allows only the app's own bundled files and the local Tauri IPC channel
  (`connect-src ipc: http://ipc.localhost`), so the UI cannot load remote content, fonts,
  images or scripts.
- No automatic update checks. Updating means installing a newer version yourself.

## What is stored, and where

All of this stays on your device in your per-user application data folder (paths are in the
[README](../README.md#where-your-data-lives) and in Settings → Data):

- The SQLite database: task definitions, occurrences and their history (completed, skipped,
  missed, delayed, with timestamps and optional notes or reasons), categories, settings,
  widget window positions, and records of which reminders were delivered.
- Automatic and manual backups (copies of that database).
- WebView storage and cache created by WebView2/WebKitGTK for the app's own origin.
- Diagnostic logs: errors and lifecycle events. **Logs never contain task titles, notes or
  skip/delay reasons**, only identifiers, counts and error codes.

The database and backups are **not encrypted**. Anyone or anything with access to your OS
user account can read them. See [SECURITY.md](SECURITY.md).

## When data can leave your device

Only through actions you take:

- **Export** (JSON or CSV) or a **manual backup**, written to a location you choose.
- Copying the data folder yourself, including through cloud-synced folders (OneDrive "Known
  Folder Move", Nextcloud, etc.). If your `%APPDATA%` or home directory is synced or backed up
  by another program, Slate's database is included in that, outside Slate's control.

Native notifications, when you enable them, are shown by your operating system's
notification service. On Windows they may appear in the notification history; on Linux the
notification daemon may log them. Notifications contain the task title.

## Network activity outside the app itself

- **Windows internet-assisted installer**: if the Microsoft Edge WebView2 Runtime is missing,
  the installer downloads Microsoft's bootstrapper from Microsoft's servers. Use the offline
  installer to avoid this. WebView2 itself is a Microsoft component with its own update
  mechanism and privacy terms, managed by Windows.
- Slate itself contacts no servers. The WebView engines (WebView2, WebKitGTK) are system
  components. Slate turns off nothing in them beyond what its CSP enforces, but it never asks
  them to load remote pages.

## Removing your data

See [INSTALL.md → Uninstall](INSTALL.md#uninstall). On Windows, tick "Delete the application
data" in the uninstaller. On Linux, delete `~/.local/share/app.slate.desktop` and
`~/.cache/app.slate.desktop`.
