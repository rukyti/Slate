// Notes library helpers: swatch colours for NoteColor, card preview text and the updated time.
// (The note windows keep their own colour map in src/features/notes; to be deduplicated.)
import type { Note, NoteColor } from "../../types";
import { formatDate, formatTime, toDateString } from "../../utils/format";

/** Accent colour of each note colour, as shown on the note's title bar. */
export const NOTE_SWATCH: Record<NoteColor, string> = {
  purple: "#9B82D3",
  yellow: "#E2C454",
  green: "#86B97C",
  pink: "#E18FB1",
  blue: "#6FA2D6",
  grey: "#9C9D97",
};

export const NOTE_COLOR_LABEL: Record<NoteColor, string> = {
  purple: "Purple", yellow: "Yellow", green: "Green", pink: "Pink", blue: "Blue", grey: "Grey",
};

export const UNTITLED = "Untitled note";

export function noteTitle(n: Pick<Note, "title">): string {
  return n.title.trim() || UNTITLED;
}

/** Plain-text preview: the lines after the title line (blank lines dropped). */
export function notePreview(n: Pick<Note, "title" | "contentText">): string {
  const lines = n.contentText.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  if (lines.length && n.title.trim() && n.title.trim() === lines[0].slice(0, n.title.trim().length)) lines.shift();
  return lines.join("\n");
}

/** Time for today, the date otherwise (with the year when it is not this year). */
export function noteUpdated(iso: string, now = new Date()): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  if (toDateString(d) === toDateString(now)) return formatTime(d);
  return formatDate(d, { year: d.getFullYear() !== now.getFullYear() });
}

/** Query for api.listNotes; blank search means no filter. */
export function notesQuery(search: string, archived: boolean) {
  return { search: search.trim() || null, archived };
}
