// Widget tabs: one section (Today / This week / This month) is shown at a time.
import type { DateFormat, Section, WidgetSection } from "../../types";
import { toDateString } from "../../utils/format";

export const SECTION_ORDER: Section[] = ["daily", "weekly", "monthly"];

/** Tab captions (shown uppercase by CSS). */
export const TAB_LABELS: Record<Section, string> = { daily: "Today", weekly: "Week", monthly: "Month" };

/** Longer names for accessible labels, the add row and the progress readout. */
export const SECTION_LABELS: Record<Section, string> = { daily: "Today", weekly: "This week", monthly: "This month" };

export function isSection(v: unknown): v is Section {
  return v === "daily" || v === "weekly" || v === "monthly";
}

/** Completion percentage of one section (0 when it has no tasks). */
export function sectionPercent(sec: Pick<WidgetSection, "completed" | "total"> | undefined): number {
  if (!sec || sec.total <= 0) return 0;
  return Math.round((Math.min(sec.completed, sec.total) / sec.total) * 100);
}

/**
 * The widget's small date line: "Saturday 12 Dec" (dmy), "Saturday, Dec 12" (mdy),
 * "Saturday 2026-12-12" (ymd), or the locale's own order (system).
 */
export function dayLine(d: Date, format: DateFormat): string {
  const weekday = d.toLocaleDateString(undefined, { weekday: "long" });
  const month = d.toLocaleDateString(undefined, { month: "short" });
  if (format === "dmy") return `${weekday} ${d.getDate()} ${month}`;
  if (format === "mdy") return `${weekday}, ${month} ${d.getDate()}`;
  if (format === "ymd") return `${weekday} ${toDateString(d)}`;
  return d.toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "short" });
}

/** Tasks still to do in a section, overdue ones from earlier included. */
export function tasksLeft(sec: Pick<WidgetSection, "items" | "overdue"> | undefined): number {
  if (!sec) return 0;
  const open = (o: { state: string }) => o.state === "pending" || o.state === "overdue" || o.state === "delayed";
  return sec.items.filter(open).length + sec.overdue.filter(open).length;
}

/** Summary on the collapsible task section: "3 left", "all done", or "" with no tasks. */
export function leftLabel(sec: Pick<WidgetSection, "items" | "overdue"> | undefined): string {
  const n = tasksLeft(sec);
  if (n > 0) return `${n} left`;
  return sec && sec.items.length + sec.overdue.length > 0 ? "all done" : "";
}
