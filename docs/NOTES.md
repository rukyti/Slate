# Sticky Notes: contract

Free-form sticky notes that live next to the task widget. There can be several at once, and each one is its own window.

## Data
- Types: `Note`, `NoteColor` and `NoteQuery` in `crates/slate-core/src/models.rs`, exported to `src/types/bindings`.
- The frontend API is in `src/services/api.ts`, in the "sticky notes" block.
- Migration `0003_notes.sql`: table `notes` with these columns:
  - `id`
  - `content_html`
  - `content_text`
  - `color`
  - `always_on_top`
  - `open`
  - `archived_at`
  - `created_at`
  - `updated_at`
  - An index on `archived_at`.
- Migration `0006_note_tasks.sql` adds `tasks_open` (1 = the note's task section is expanded).
- Positions and sizes go in the existing `window_positions` table, under the label `note-<id>`. Deleting a note removes that row too.
- Limits: `content_html` is at most 200 KB. A longer note is rejected with the `invalid` code.
- Every change emits `slate://changed` with the scope `notes`.

## Allowed HTML subset
- Allowed tags: `div`, `p`, `br`, `b`, `strong`, `i`, `em`, `u`, `s`, `strike`, `ul`, `ol`, `li`, `span`.
- Allowed attributes:
  - `data-checked="true|false"`, on `li` only.
  - `class="checklist"`, on `ul` only.
- Anything else is dropped:
  - Tags not on the list are removed, but their text is kept.
  - `<script>` and `<style>` are removed together with their contents.
- Where each side sanitises:
  - The frontend sanitises before saving and before rendering, in `src/features/notes/sanitize.ts`.
  - Rust re-sanitises on save. `content_text` is derived in Rust: block elements and `br` become newlines, and entities are decoded.
- `title` is the first non-empty line of the text, cut to 80 characters.

## Windows
- Each note window is labelled `note-<id>` and loads the same bundle; `main.ts` sends `note-*` labels to `NoteApp`.
- The window has no decorations, is not shown in the taskbar, and can be resized. Its default size is 300×320 and its minimum is 200×140.
- When the app starts, every note with `open = 1` and not archived is reopened at its saved position.
- `close_note` destroys the window and sets `open = 0`. Alt+F4 does the same.
- `archive_note` closes the window. `restore_note` brings the note back as active but closed.
- Layering:
  - Normal notes use the same desktop-layer behaviour as the task widget, under `settings.widget.desktop_mode`.
  - Notes with `always_on_top` set use `set_always_on_top(true)` and skip the desktop layer.
- Capability `notes.json` applies to windows `note-*` and grants:
  - drag and resize-drag
  - `set-always-on-top`
  - close, set-focus, set-size
  - menu new/popup
  - the event listen permissions
- The tray menu has two new items: "New note" and "Show all notes".

## Note window UI
- Every sticky, the main one included, has the same layout: title bar, task section, text.
- A thin title bar in the note's accent colour, which is also the drag region. It holds `+` (new note) on the left, and the dashboard key, `•••` (menu) and `×` (close) on the right.
- Below it, today's tasks in a collapsible section ("Tasks · 3 left", a disclosure button). It uses the same rows and actions as the main sticky (`TaskPanel.svelte`); the main sticky adds its Today / Week / Month tabs. Whether it is expanded is kept per note (`tasks_open`) and, for the main sticky, in `settings.widget.tasksOpen`.
- The text fills the rest (`NoteText.svelte`, shared with the main sticky).
- The body follows Settings > Appearance > Sticky notes: dark charcoal with a colour bar, or tinted with the note colour, and high contrast.
- The `•••` menu has:
  - the colour swatches
  - "Always on top"
  - "Convert selection to task"
  - "Open dashboard"
  - "Open notes library"
  - "Archive note"
- Small format keys (bold, italic, underline, strikethrough, bullet list, checklist) appear only when the note has focus. Keyboard shortcuts also work: Ctrl+B, Ctrl+I, Ctrl+U, Ctrl+Shift+X for strikethrough, Ctrl+Shift+8 for bullets, Ctrl+Shift+C for a checklist.
- Autosave runs 500 ms after typing stops, and again on blur and on close.
- New notes take the note colour from Settings > Appearance > Sticky notes.

## The main sticky's text
- Stored as an ordinary note, so search, backup and the library cover it. `settings.widget.noteId` points at it.
- The note is created by `save_widget_note` the first time something is written, and again if the old one was archived or deleted. Only the store sets `noteId`; `update_settings` keeps the stored value.
- Opening that note from the library shows the main sticky instead of a second window.

## Dashboard
- The sidebar gets a "Notes" entry. It opens a library view with:
  - a search box
  - an Active / Archive tab
  - cards showing the title, a preview, the colour and the updated time
- Actions on a card: Open on desktop, Archive, Restore, and Delete (after a confirm dialog; also offered on active notes).
- The global search also returns matching notes.
- Navigation view names: `notes` and `notes-archive`.
