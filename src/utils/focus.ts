// Keyboard focus helpers shared by the in-window dialogs and menus.

const FOCUSABLE = 'button:not(:disabled), [href], input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])';

/** Focusable elements inside `root`, in document order. */
export function focusables(root: HTMLElement): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(FOCUSABLE)];
}

/** Keeps Tab and Shift+Tab cycling inside a modal. Call it from the modal's keydown handler. */
export function trapTab(e: KeyboardEvent, root: HTMLElement): void {
  if (e.key !== "Tab") return;
  const list = focusables(root);
  if (!list.length) { e.preventDefault(); return; }
  const i = list.indexOf(document.activeElement as HTMLElement);
  // i is -1 while the modal box itself has focus; Shift+Tab from there wraps to the end too.
  if (e.shiftKey && i <= 0) { e.preventDefault(); list[list.length - 1].focus(); }
  else if (!e.shiftKey && i === list.length - 1) { e.preventDefault(); list[0].focus(); }
}

/** Moves focus one step through `list` (arrow keys in a menu), wrapping at both ends. */
export function moveFocus(list: HTMLElement[], step: 1 | -1): void {
  if (!list.length) return;
  const i = list.indexOf(document.activeElement as HTMLElement);
  list[(i + step + list.length) % list.length].focus();
}
