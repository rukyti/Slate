# Security

Slate is an offline desktop app that handles personal but low-sensitivity data: task lists.
The main goals are that **content shown in the WebView can never gain more power than the
UI needs**, and that **imported or restored files cannot corrupt or exfiltrate data**.

## Threat model (in scope)

- Malicious or malformed content in task titles, notes, or imported JSON / restored backup
  files (script injection, SQL injection, oversized input, schema confusion).
- CSV exports opened in spreadsheet software (formula injection).
- Accidental data loss: failed migrations, partial writes, restoring a bad file.

Out of scope: an attacker who already runs code as your OS user, who can read the database
directly, and physical access to an unlocked machine.

## WebView hardening

- **No remote content.** The frontend is bundled into the binary and served over Tauri's
  custom protocol, and production builds have no dev server.
- **Content Security Policy** (`src-tauri/tauri.conf.json`):

  ```
  default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline';
  img-src 'self' data:; font-src 'self'; connect-src ipc: http://ipc.localhost;
  object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'
  ```

  This rules out inline scripts, `eval`, remote scripts, styles, fonts and images, iframes,
  plugins and form posts. `style-src 'unsafe-inline'` is allowed for component-scoped styles
  and style attributes such as progress widths and theme variables. CSS cannot execute
  script.
- `withGlobalTauri: false` (no `window.__TAURI__` global) and `freezePrototype: true`, which
  guards against prototype-pollution gadgets reaching the IPC layer.
- **User text is rendered as plain text only.** Svelte's `{@html}` is never used for user
  content, so titles and notes cannot inject markup.

## Minimal Tauri capabilities

`src-tauri/capabilities/default.json` grants the three windows (`widget`, `master`,
`quickadd`) only:

- `core:event:allow-listen` / `allow-unlisten`, to receive `slate://changed`
- `core:window:allow-start-dragging`, `allow-start-resize-dragging`, `allow-close`,
  `allow-hide`, `allow-set-focus`, for the frameless widget chrome

The frontend has **no** filesystem, shell, process, opener, HTTP or clipboard-manager
permissions. If native file pickers are invoked from the frontend (the `@tauri-apps/plugin-dialog`
package is a dependency), only the dialog permissions themselves (`dialog:allow-open`,
`dialog:allow-save`, `dialog:allow-message`, `dialog:allow-ask`) may be added. A dialog only
returns a path the user picked, and the file I/O still happens in a Rust command. Any change
to the capability file must be listed here. All data access goes through Slate's own `#[tauri::command]`
functions. Any file paths those functions use come from native dialogs or app directories
resolved in Rust. The frontend never passes arbitrary paths. Opening the data folder is done
in Rust with a path computed in Rust.

## Rust-side validation

- Every command validates its arguments: string length limits, enum values, date and time
  formats, id existence, and sane ranges such as reset hour, retention count and opacity. It
  returns typed errors (`code` and `message`) instead of panicking.
- **All SQL is parameterised** (rusqlite `params!`). There is no string-built SQL from user
  input, and the frontend cannot send SQL.
- Mutations run inside transactions. Uniqueness constraints (for example one occurrence per
  task per period) make reconciliation idempotent even if it runs twice.
- **Import and restore** are validated before anything changes. Slate checks the JSON schema
  version and structure, and for backups the SQLite header, `PRAGMA integrity_check` and
  schema version compatibility. It then takes a safety backup of the current database,
  applies the change transactionally, and asks the user to confirm. A failed restore leaves
  the current database untouched. Details are in [DATA.md](DATA.md).
- Slate never recreates an empty database over an existing file that fails to open. It
  enters recovery mode instead.

## CSV formula-injection protection

When exporting CSV, any cell that begins with `=`, `+`, `-`, `@`, a tab or a carriage return
is prefixed with a single quote (`'`), so spreadsheet software treats it as text and not as
a formula. Fields are quoted according to RFC 4180.

## Logging

Logs record errors, migrations, scheduler wake-ups and platform capability detection. **They
never include task titles, notes, or delay/skip reasons**, only ids, counts, durations and
error codes, so logs can be attached to bug reports safely.

## Data at rest

The SQLite database and its backups are **not encrypted**. They rely on your OS account's
file permissions (per-user `%APPDATA%` on Windows, your home directory's permissions on
Linux). If you need encryption at rest, use full-disk encryption
(BitLocker, LUKS) or an encrypted home directory.

## Distribution integrity

- Release builds are **not code-signed** (no Authenticode on Windows, no signed repository
  on Linux). Verify downloads with the `SHA256SUMS-*.txt` files published next to them.
- CI builds the installers from a tagged commit on GitHub-hosted runners
  (`.github/workflows/release.yml`) without third-party secrets.
- The Windows NSIS installer is per-user and never requests elevation.

## Reporting a vulnerability

Until a public repository and a security contact exist, report issues privately to the
maintainer instead of in a public issue. Please don't include your own task data in reports.
