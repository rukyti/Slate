// WCAG 2.x contrast for the main colour tokens: 4.5:1 for body and secondary text, 3:1 for
// control borders. Token values are read straight from the stylesheets.
import { describe, it, expect } from "vitest";
import { readFileSync } from "node:fs";
import { NOTE_COLORS } from "../../src/features/notes/colors";

// Vitest runs from the project root.
const css = (f: string) => readFileSync(`src/styles/${f}`, "utf8");

/** Hex custom properties declared in the first rule whose selector is exactly `selector`. */
function tokens(file: string, selector: string): Record<string, string> {
  const src = css(file);
  const at = src.indexOf(`${selector} {`);
  if (at < 0) throw new Error(`${selector} not found in ${file}`);
  const body = src.slice(src.indexOf("{", at) + 1, src.indexOf("}", at));
  const out: Record<string, string> = {};
  for (const m of body.matchAll(/(--[\w-]+):\s*(#[0-9a-fA-F]{6})\b/g)) out[m[1]] = m[2];
  return out;
}

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)
    .map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

const AA_TEXT = 4.5;
const AA_UI = 3;

describe("contrast helper", () => {
  it("matches known WCAG values", () => {
    expect(contrast("#000000", "#FFFFFF")).toBeCloseTo(21, 5);
    expect(contrast("#777777", "#FFFFFF")).toBeCloseTo(4.48, 2);
  });
});

describe("dashboard / quick add tokens (lcd.css)", () => {
  const base = tokens("lcd.css", ":root");
  const variants: Record<string, Record<string, string>> = {
    "sage light": base,
    "grey light": { ...base, ...tokens("lcd.css", ':root[data-lcd="grey"]') },
    "amber light": { ...base, ...tokens("lcd.css", ':root[data-lcd="amber"]') },
    "sage dark": { ...base, ...tokens("lcd.css", ':root[data-theme="dark"]') },
    "grey dark": { ...base, ...tokens("lcd.css", ':root[data-theme="dark"][data-lcd="grey"]') },
    "amber dark": { ...base, ...tokens("lcd.css", ':root[data-theme="dark"][data-lcd="amber"]') },
  };
  for (const [name, t] of Object.entries(variants)) {
    it(`${name}: text and control borders meet AA`, () => {
      expect(contrast(t["--ink"], t["--scr"])).toBeGreaterThanOrEqual(AA_TEXT);
      expect(contrast(t["--ink"], t["--scr-2"])).toBeGreaterThanOrEqual(AA_TEXT);
      expect(contrast(t["--ink"], t["--field"])).toBeGreaterThanOrEqual(AA_TEXT);
      expect(contrast(t["--ink-inv"], t["--ink"])).toBeGreaterThanOrEqual(AA_TEXT);
      expect(contrast(t["--ink-2"], t["--scr"])).toBeGreaterThanOrEqual(AA_TEXT);
      expect(contrast(t["--ink-2"], t["--scr-2"])).toBeGreaterThanOrEqual(AA_TEXT);
      expect(contrast(t["--ink-2"], t["--field"])).toBeGreaterThanOrEqual(AA_TEXT);
      expect(contrast(t["--field-line"], t["--scr"])).toBeGreaterThanOrEqual(AA_UI);
      expect(contrast(t["--field-line"], t["--field"])).toBeGreaterThanOrEqual(AA_UI);
    });
  }
});

const STICKY = ':root:is([data-window="widget"], [data-window^="note-"])';

/** color-mix(in srgb, bar p%, white), as the "colour" note style computes the body. */
function tint(bar: string, p: number): string {
  const ch = [1, 3, 5].map((i) => parseInt(bar.slice(i, i + 2), 16));
  return "#" + ch.map((c) => Math.round(c * p + 255 * (1 - p)).toString(16).padStart(2, "0")).join("");
}

describe("stickies (widget and notes)", () => {
  it("dark style: text, secondary and faint text meet AA; every bar colour carries its glyphs", () => {
    const w = tokens("widget.css", STICKY);
    expect(contrast(w["--w-ink"], w["--w-surface"])).toBeGreaterThanOrEqual(AA_TEXT);
    expect(contrast(w["--w-ink-2"], w["--w-surface"])).toBeGreaterThanOrEqual(AA_TEXT);
    expect(contrast(w["--w-ink-2"], w["--w-raised"])).toBeGreaterThanOrEqual(AA_TEXT);
    // Completed task titles use --w-ink-3.
    expect(contrast(w["--w-ink-3"], w["--w-surface"])).toBeGreaterThanOrEqual(AA_TEXT);
    for (const c of Object.values(NOTE_COLORS)) expect(contrast(c.fg, c.bar)).toBeGreaterThanOrEqual(AA_TEXT);
  });

  it("colour style: text on every tinted body and raised surface meets AA", () => {
    const w = tokens("widget.css", `${STICKY}[data-note-style="color"]`);
    for (const c of Object.values(NOTE_COLORS)) {
      for (const bg of [tint(c.bar, 0.3), tint(c.bar, 0.15)]) {
        expect(contrast(w["--w-ink"], bg)).toBeGreaterThanOrEqual(AA_TEXT);
        expect(contrast(w["--w-ink-2"], bg)).toBeGreaterThanOrEqual(AA_TEXT);
        expect(contrast(w["--w-ink-3"], bg)).toBeGreaterThanOrEqual(AA_TEXT);
      }
    }
  });

  it("high contrast: black glyphs on every bar, full-strength text on both bodies", () => {
    for (const c of Object.values(NOTE_COLORS)) expect(contrast("#000000", c.bar)).toBeGreaterThanOrEqual(7);
    const dark = tokens("widget.css", `${STICKY}[data-contrast="more"]`);
    const light = tokens("widget.css", `${STICKY}[data-contrast="more"][data-note-style="color"]`);
    for (const t of [dark, light]) expect(contrast(t["--w-ink-2"], t["--w-surface"])).toBeCloseTo(21, 5);
  });

  it("note windows use the same tokens", () => {
    const src = css("notes.css");
    expect(src).toMatch(/--sn-bg: var\(--w-surface\)/);
    expect(src).toMatch(/--sn-fg-2: var\(--w-ink-2\)/);
  });

  it("quick add (sage light) text meets AA", () => {
    const q = tokens("widget.css", ':root:is([data-window="widget"], [data-window="quickadd"], [data-window^="note-"])');
    expect(contrast(q["--w-ink"], q["--w-surface"])).toBeGreaterThanOrEqual(AA_TEXT);
    expect(contrast(q["--w-ink-2"], q["--w-surface"])).toBeGreaterThanOrEqual(AA_TEXT);
    expect(contrast(q["--w-ink-2"], q["--w-raised"])).toBeGreaterThanOrEqual(AA_TEXT);
  });
});
