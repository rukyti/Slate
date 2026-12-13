// Note windows are labelled `note-<id>`.
export const NOTE_LABEL_PREFIX = "note-";

/** The note id in a window label, or null when the label is not a note window. */
export function noteIdFromLabel(label: string): number | null {
  const m = /^note-(\d+)$/.exec(label);
  if (!m) return null;
  const id = Number(m[1]);
  return Number.isSafeInteger(id) && id > 0 ? id : null;
}
