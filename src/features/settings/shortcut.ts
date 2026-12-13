// Key-capture helpers for global shortcut settings.
import type { ShortcutAction, ShortcutSettings } from "../../types";

export const DEFAULT_SHORTCUTS: ShortcutSettings = { quickAdd: "Ctrl+Alt+N", openMaster: "Ctrl+Alt+S", toggleWidget: "Ctrl+Alt+W" };

export const SHORTCUT_ROWS: { action: ShortcutAction; key: keyof ShortcutSettings; label: string; description: string }[] = [
  { action: "quick_add", key: "quickAdd", label: "Quick add", description: "Opens a small quick-add window." },
  { action: "open_master", key: "openMaster", label: "Open Slate", description: "Shows this window." },
  { action: "toggle_widget", key: "toggleWidget", label: "Show or hide the widget", description: "Toggles the desktop widget." },
];

type KeyLike = Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">;

const MODIFIER_KEYS = new Set(["Control", "Alt", "AltGraph", "Shift", "Meta", "OS", "Super", "Hyper", "CapsLock", "Fn"]);
const NAMED_CODES = new Set([
  "Space", "Enter", "Tab", "Backspace", "Delete", "Insert", "Home", "End", "PageUp", "PageDown",
  "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Minus", "Equal", "Comma", "Period", "Slash",
  "Backslash", "Semicolon", "Quote", "Backquote", "BracketLeft", "BracketRight", "PrintScreen",
]);

/** Main (non-modifier) key name in accelerator syntax, or null for modifier-only presses. */
export function keyName(e: Pick<KeyboardEvent, "key" | "code">): string | null {
  if (MODIFIER_KEYS.has(e.key)) return null;
  const code = e.code ?? "";
  let m: RegExpMatchArray | null;
  if ((m = code.match(/^Key([A-Z])$/))) return m[1];
  if ((m = code.match(/^Digit(\d)$/))) return m[1];
  if ((m = code.match(/^Numpad(\d)$/))) return `Num${m[1]}`;
  if (/^F([1-9]|1\d|2[0-4])$/.test(code)) return code;
  if (NAMED_CODES.has(code)) return code;
  if (/^F([1-9]|1\d|2[0-4])$/.test(e.key)) return e.key;
  if (e.key && e.key.length === 1 && /[a-z0-9]/i.test(e.key)) return e.key.toUpperCase();
  return null;
}

/**
 * Formats a key press as an accelerator such as "Ctrl+Alt+N". Returns null while only
 * modifiers are held, or for a plain key without a modifier (function keys excepted),
 * which would hijack normal typing system-wide.
 */
export function formatAccelerator(e: KeyLike): string | null {
  const key = keyName(e);
  if (!key) return null;
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Super");
  if (mods.length === 0 && !/^F\d+$/.test(key)) return null;
  if (mods.length === 1 && mods[0] === "Shift" && !/^F\d+$/.test(key)) return null;
  return [...mods, key].join("+");
}
