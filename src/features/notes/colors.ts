// The one sticky palette: title-bar colours of the main sticky and of every note, named after
// the Sticky Notes colours they stand for. The bar text and icons use `fg`, chosen for at least
// 4.5:1 contrast against `bar`.
import type { NoteColor } from "../../types";

export interface NoteSwatch { label: string; bar: string; fg: string }

export const NOTE_COLORS: Record<NoteColor, NoteSwatch> = {
  yellow: { label: "Yellow", bar: "#E2C95E", fg: "#2A2410" },
  green: { label: "Green", bar: "#8EBE82", fg: "#15220F" },
  pink: { label: "Pink", bar: "#E296B3", fg: "#2C1520" },
  purple: { label: "Purple", bar: "#A88DD6", fg: "#1D1729" },
  blue: { label: "Blue", bar: "#86ADDB", fg: "#111D2B" },
  grey: { label: "Grey", bar: "#A6A6A2", fg: "#1C1C1C" },
};

export const NOTE_COLOR_ORDER: NoteColor[] = ["yellow", "green", "pink", "purple", "blue", "grey"];

export function swatchFor(c: NoteColor | null | undefined): NoteSwatch {
  return (c && NOTE_COLORS[c]) || NOTE_COLORS.purple;
}
