# Accessibility

What Slate supports today, and what it does not yet.

## Zoom

Works in every window: the sticky widget, the dashboard, quick add and sticky notes.

| Keys | Action |
| --- | --- |
| Ctrl + `=` or Ctrl + `+` (also numpad +) | Zoom in |
| Ctrl + `-` (also numpad −) | Zoom out |
| Ctrl + `0` | Reset to 100% |
| Ctrl + mouse wheel / touchpad pinch | Zoom in or out |

- Steps: 50, 67, 80, 90, 100, 110, 125, 150, 175 and 200%.
- A small "Zoom 125%" label appears for about a second.
- Each kind of window remembers its own zoom (widget, dashboard, quick add, notes). All sticky
  notes share one zoom, so zooming one note zooms the others too. The value is kept locally in the
  window's storage, not in the settings file, so it is not part of backups.
- Settings > Appearance > Zoom has − / + / Reset buttons for the dashboard.
- On macOS, Cmd works in place of Ctrl.

## Text size

Settings > Appearance > Text size (small / medium / large) applies to the widget, quick add,
sticky notes and the dashboard. Zoom and text size combine.

## Keyboard

- Every control can be reached with Tab and shows a visible 2px focus ring.
- Dashboard: the first Tab stop is a "Skip to content" link that jumps past the title bar and
  sidebar. Ctrl+F focuses search, Ctrl+N opens a new task, Escape closes the task editor or the
  task panel.
- Menus and dialogs: arrow keys move, Enter/Space activates, Escape closes and focus goes back to
  the control that opened them. Dialogs keep Tab inside them while open.
- Widget: the section tabs use Left/Right/Home/End. On a task row: Space ticks it, Enter or F2
  edits, Delete archives, Shift+F10 or the Menu key opens the row menu, Up/Down move between rows,
  Alt+Up/Down reorder. Ctrl+N adds a task.
- Sticky notes: Ctrl+B / I / U, Ctrl+Shift+X (strikethrough), Ctrl+Shift+8 (bullets),
  Ctrl+Shift+C (checklist), Ctrl+Enter ticks a checklist item, Ctrl+N makes a new note.
- Global shortcuts (quick add, open dashboard, show/hide widget) are set in Settings > Keyboard
  shortcuts.

## Operating system settings

- **Reduced motion**: when the OS asks for reduced motion, all transitions and animations are
  turned off, whatever the Animations setting says. Turning Animations off in Settings does the same.
- **Increased contrast**: Settings > Appearance > Sticky notes > High contrast (Off / On / Follow
  system; the default follows `prefers-contrast: more`). Every window then sets
  `data-contrast="more"`: secondary text uses the full text colour and hairlines become solid; the
  stickies get a black or white body and black glyphs on the title bar.
- **Windows High Contrast / forced colours**: system colours are used for focus rings, selected
  items (tabs, navigation, segmented controls, switches) and ticked checkboxes, so they stay
  visible. Controls that are normally borderless get a border, title bars get a line under them,
  and colour swatches keep their colours.
- **Dark mode**: Settings > Appearance > Theme can follow the system, and the sticky note style can
  follow the theme.
- The collapsible task section of each sticky is a disclosure button (`aria-expanded`,
  `aria-controls`); Enter and Space toggle it.

## Screen readers

- Icon-only buttons have names (for example "Minimise", "Note menu", "Open dashboard").
- Toasts and the zoom label are announced through a polite live region; errors use `role="alert"`.
- Dashboard views have one `h1` each, with `h2`/`h3` for sections.
- Widget tasks are exposed as checkboxes named by the task title, with priority, time and state in
  the description. The progress bar has a text value ("3 of 5 done").
- Colour is not the only signal: note colours have names (menu and library), task states also use
  text and pattern, priority has text.

## Contrast

Main text and background pairs meet WCAG AA (4.5:1 for text, 3:1 for control borders) in every
theme and tint. `tests/frontend/a11y-contrast.test.ts` checks them against the stylesheets.

## Known gaps

- The "missed" status tone in charts and the calendar (`--tone-missed`) is about 2.5:1 against the
  light surfaces. Missed days also show in text in the day detail and history, but the heatmap
  itself relies on shade.
- Secondary text on hover and selected backgrounds (`--ink-2` on `--scr-3`) is about 3.8:1 in the
  light themes.
- Zoom does not resize the sticky widget or note windows; content reflows inside the current
  window size. Quick add does grow its window to fit.
- Drag-to-reorder in the widget has a keyboard alternative (Alt+Up/Down), but resizing windows
  needs a mouse or the OS window keys.
- Native context menus come from the OS; the in-page fallback menu is used only when native menus
  are unavailable.
- Screen reader testing has been done against the markup, not yet with NVDA, Narrator, VoiceOver
  and Orca on real builds.
