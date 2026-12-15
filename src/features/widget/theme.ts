// Applies appearance settings to <html> as data attributes / custom properties consumed by
// lcd.css, widget.css and notes.css. "system" values follow the OS live (watchMedia).
import type { AppearanceSettings, ContrastMode, NoteColor, NoteStyle } from "../../types";
import { swatchFor } from "../notes/colors";

export function resolveScheme(theme: AppearanceSettings["theme"], prefersDark: boolean): "light" | "dark" {
  return theme === "system" ? (prefersDark ? "dark" : "light") : theme;
}

/** "theme" follows the app theme the way Sticky Notes' colour mode does: light = tinted body. */
export function resolveNoteStyle(style: NoteStyle | undefined, scheme: "light" | "dark"): "dark" | "color" {
  if (style === "color") return "color";
  if (style === "theme") return scheme === "light" ? "color" : "dark";
  return "dark";
}

export function resolveContrast(mode: ContrastMode | undefined, prefersMore: boolean): "more" | "normal" {
  return mode === "on" || ((mode ?? "system") === "system" && prefersMore) ? "more" : "normal";
}

/** data-contrast drives the high-contrast rules in base.css; every window sets it. */
export function applyContrast(mode: ContrastMode | undefined, prefersMore: boolean, root: HTMLElement = document.documentElement) {
  root.dataset.contrast = resolveContrast(mode, prefersMore);
}

/** Title-bar colour of a sticky window (--w-bar / --w-bar-fg). */
export function applyNoteColor(c: NoteColor | null | undefined, root: HTMLElement = document.documentElement) {
  const s = swatchFor(c);
  root.dataset.color = c ?? "purple";
  root.style.setProperty("--w-bar", s.bar);
  root.style.setProperty("--w-bar-fg", s.fg);
}

/** What the widget and note windows share: body style, contrast, text size, animations. */
export function applyStickyLook(a: AppearanceSettings, prefersDark: boolean, prefersMore: boolean, root: HTMLElement = document.documentElement) {
  root.dataset.noteStyle = resolveNoteStyle(a.noteStyle, resolveScheme(a.theme, prefersDark));
  applyContrast(a.highContrast, prefersMore, root);
  root.dataset.fontSize = a.fontSize;
  root.dataset.animations = a.animations ? "on" : "off";
}

export function applyAppearance(a: AppearanceSettings, prefersDark: boolean, prefersMore = false, root: HTMLElement = document.documentElement) {
  const scheme = resolveScheme(a.theme, prefersDark);
  root.dataset.scheme = scheme;
  applyLcd(a, scheme, root);
  applyStickyLook(a, prefersDark, prefersMore, root);
  applyNoteColor(a.noteColor, root);
  root.dataset.density = a.compact ? "compact" : "comfortable";
  const op = Math.min(1, Math.max(0.35, Number.isFinite(a.widgetOpacity) ? a.widgetOpacity : 1));
  root.style.setProperty("--note-opacity", String(op));
}

/** Subscribe to a media query; calls back now and on every change. Returns an unsubscribe. */
export function watchMedia(query: string, cb: (matches: boolean) => void): () => void {
  const mq = window.matchMedia(query);
  const h = (e: MediaQueryListEvent) => cb(e.matches);
  mq.addEventListener?.("change", h);
  cb(mq.matches);
  return () => mq.removeEventListener?.("change", h);
}

/** Subscribe to OS light/dark changes; returns an unsubscribe function. */
export const watchColorScheme = (cb: (dark: boolean) => void) => watchMedia("(prefers-color-scheme: dark)", cb);
/** Subscribe to the OS "increase contrast" preference. */
export const watchContrast = (cb: (more: boolean) => void) => watchMedia("(prefers-contrast: more)", cb);

/** Retro LCD attributes read by styles/lcd.css: data-theme (light = Panel, dark = Backlit),
 *  data-lcd (screen tint) and data-texture (pixel grid strength). Shared by all windows. */
export function applyLcd(a: AppearanceSettings, scheme: "light" | "dark", root: HTMLElement = document.documentElement) {
  root.dataset.theme = scheme;
  root.style.colorScheme = scheme;
  root.dataset.lcd = a.lcdTint ?? "sage";
  root.dataset.texture = a.pixelTexture ?? "subtle";
}
