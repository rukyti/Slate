# Security

Slate is an offline app holding task lists. What I care about: whatever shows up in the
webview can't do more than the UI needs, and imported or restored files can't corrupt your
data. Someone already running code as your user, or sitting at your unlocked machine, is out
of scope.

## Webview

- Only bundled files are loaded; there's no remote content. The CSP (`tauri.conf.json`) is:

  ```
  default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline';
  img-src 'self' data:; font-src 'self'; connect-src ipc: http://ipc.localhost;
  object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'
  ```

  `'unsafe-inline'` is for styles only (component styles, widths, theme variables).
- `withGlobalTauri: false` and `freezePrototype: true`.
- Task text is always rendered as plain text. Note text is a small HTML subset that's
  sanitised in the frontend before it's shown and again in Rust when it's saved.

## Capabilities

The windows only get what their own chrome needs: listen for events, drag, resize, close,
zoom, the context menu, minimise / maximise, and set size for the widget and quick add
(`src-tauri/capabilities/`). No filesystem, shell, opener, HTTP or process permissions. Every
data access goes through Slate's own commands, and file paths come from native dialogs or
from Rust, never from the frontend.

## Rust side

- Every command checks its arguments (lengths, enums, dates, ranges) and returns a typed error
  instead of panicking.
- All SQL is parameterised. Mutations run in transactions, and unique keys make reconcile
  safe to run twice.
- Import and restore validate everything first, take a safety backup and then apply in one
  transaction. See [DATA.md](DATA.md).
- A database that fails to open is never replaced with an empty one.
- CSV cells starting with `=`, `+`, `-`, `@`, tab or CR get a leading `'`.
- Logs hold ids, counts and error codes only, never task titles, notes or reasons, so they're
  safe to attach to a bug report.

## Data at rest

The database and backups aren't encrypted; they rely on your account's file permissions. Use
BitLocker or LUKS if you need more.

## Releases

Installers aren't code-signed. They're built from tags on GitHub-hosted runners
(`.github/workflows/release.yml`) with no extra secrets, and each release has `SHA256SUMS`
files. The NSIS installer never asks for admin.

## Reporting a problem

Please use GitHub's private "Report a vulnerability" option on the repo rather than a public
issue, and leave your own task data out of it.
