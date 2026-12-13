// Title-bar accent of the sticky widget. The six swatches are the sticky-note accents (copied
// from features/notes/colors.ts so the widget does not depend on the notes feature); `fg` is the
// glyph colour on the bar, at least 4.5:1 against `bar`.
//
// The appearance setting `widgetColor` keeps its older names; each maps to the closest swatch:
//   classic_yellow -> yellow   soft_sage -> green   dusty_blue -> blue
//   soft_pink -> pink          graphite -> grey     warm_white -> purple
// There is no white swatch: "warm white" takes the Sticky Notes purple, which is also the
// fallback for unknown values.
import type { WidgetColor } from "../../types";

export interface Accent { bar: string; fg: string }

export const ACCENTS = {
  yellow: { bar: "#E2C95E", fg: "#2A2410" },
  green: { bar: "#8EBE82", fg: "#15220F" },
  pink: { bar: "#E296B3", fg: "#2C1520" },
  purple: { bar: "#A88DD6", fg: "#1D1729" },
  blue: { bar: "#86ADDB", fg: "#111D2B" },
  grey: { bar: "#A6A6A2", fg: "#1C1C1C" },
} satisfies Record<string, Accent>;

export const WIDGET_ACCENT: Record<WidgetColor, keyof typeof ACCENTS> = {
  classic_yellow: "yellow",
  soft_sage: "green",
  dusty_blue: "blue",
  soft_pink: "pink",
  warm_white: "purple",
  graphite: "grey",
};

export function accentFor(c: WidgetColor | null | undefined): Accent {
  return ACCENTS[(c && WIDGET_ACCENT[c]) || "purple"];
}
