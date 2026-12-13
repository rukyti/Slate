// Applies appearance settings to <html> as data attributes / custom properties consumed by
// lcd.css and widget.css (incl. the widget's title-bar accent, --w-bar / --w-bar-fg). "system" follows prefers-color-scheme live.
import type { AppearanceSettings } from "../../types";
import { accentFor } from "./accent";

export function resolveScheme(theme: AppearanceSettings["theme"], prefersDark: boolean): "light" | "dark" {
  return theme === "system" ? (prefersDark ? "dark" : "light") : theme;
}

export function applyAppearance(a: AppearanceSettings, prefersDark: boolean, root: HTMLElement = document.documentElement) {
  const scheme = resolveScheme(a.theme, prefersDark);
  root.dataset.scheme = scheme;
  applyLcd(a, scheme, root);
  root.dataset.color = a.widgetColor;
  const accent = accentFor(a.widgetColor);
  root.style.setProperty("--w-bar", accent.bar);
  root.style.setProperty("--w-bar-fg", accent.fg);
  root.dataset.fontSize = a.fontSize;
  root.dataset.density = a.compact ? "compact" : "comfortable";
  root.dataset.animations = a.animations ? "on" : "off";
  const op = Math.min(1, Math.max(0.35, Number.isFinite(a.widgetOpacity) ? a.widgetOpacity : 1));
  root.style.setProperty("--note-opacity", String(op));
}

/** Subscribe to OS light/dark changes; returns an unsubscribe function. */
export function watchColorScheme(cb: (dark: boolean) => void): () => void {
  const mq = window.matchMedia("(prefers-color-scheme: dark)");
  const h = (e: MediaQueryListEvent) => cb(e.matches);
  mq.addEventListener?.("change", h);
  cb(mq.matches);
  return () => mq.removeEventListener?.("change", h);
}

/** Retro LCD attributes read by styles/lcd.css: data-theme (light = Panel, dark = Backlit),
 *  data-lcd (screen tint) and data-texture (pixel grid strength). Shared by all windows. */
export function applyLcd(a: AppearanceSettings, scheme: "light" | "dark", root: HTMLElement = document.documentElement) {
  root.dataset.theme = scheme;
  root.style.colorScheme = scheme;
  root.dataset.lcd = a.lcdTint ?? "sage";
  root.dataset.texture = a.pixelTexture ?? "subtle";
}
