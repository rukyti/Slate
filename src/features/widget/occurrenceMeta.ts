// Derives the small meta chips shown on a widget row. Kept pure for testing.
import type { Occurrence } from "../../types";
import { formatDate, formatTime, parseDate, toDateString } from "../../utils/format";
import { daysBetween, dueProductivityDate, hasExplicitDue } from "../schedule/scheduleModel";

export interface Chip { kind: "time" | "overdue" | "delayed" | "earlier" | "day" | "skipped" | "missed" | "due"; text: string; title?: string }

export interface ChipContext {
  /** Today's productivity date ("YYYY-MM-DD"); defaults to the local date. */
  today?: string;
  /** Daily reset time "HH:MM" (date-only deadlines sit at the next reset). */
  resetTime?: string;
}

function productivityToday(resetTime: string): string {
  const [h, m] = resetTime.split(":").map(Number);
  const offset = Number.isFinite(h) && Number.isFinite(m) ? (h * 60 + m) * 60_000 : 0;
  return toDateString(new Date(Date.now() - offset));
}

/** "Due today 17:00", "Due tomorrow", "Due Fri 1 Jan · in 20 d". */
export function dueChip(o: Occurrence, ctx: ChipContext = {}): Chip | null {
  const reset = ctx.resetTime ?? "00:00";
  if (!hasExplicitDue(o, reset)) return null;
  const today = ctx.today ?? productivityToday(reset);
  const due = dueProductivityDate(o, reset);
  const n = daysBetween(today, due);
  const time = o.hasDueTime ? ` ${formatTime(o.effectiveDeadlineUtc)}` : "";
  const title = `Due ${formatDate(due, { weekday: true, year: true })}${time}`;
  if (n === 0) return { kind: "due", text: `Due today${time}`, title };
  if (n === 1) return { kind: "due", text: `Due tomorrow${time}`, title };
  const when = n > 0 ? `in ${n} d` : `${-n} d ago`;
  return { kind: "due", text: `Due ${formatDate(due, { weekday: true })}${time} · ${when}`, title };
}

const SPECIFIC_DAY_MS = 36 * 3600 * 1000;

function weekdayShort(d: Date) { return d.toLocaleDateString(undefined, { weekday: "short" }); }

/** Weekly/monthly occurrences pinned to a specific day (rather than "any time this period"). */
export function isSpecificDay(o: Occurrence): boolean {
  if (o.section === "daily") return false;
  const deadline = new Date(o.effectiveDeadlineUtc).getTime();
  const scheduled = parseDate(o.scheduledDate).getTime();
  return Number.isFinite(deadline) && deadline - scheduled < SPECIFIC_DAY_MS;
}

export function occurrenceChips(o: Occurrence, ctx: ChipContext = {}): Chip[] {
  const chips: Chip[] = [];
  const done = o.state === "completed";
  if (o.state === "skipped") chips.push({ kind: "skipped", text: "Skipped", title: o.skipReason ?? undefined });
  if (o.state === "missed") chips.push({ kind: "missed", text: "Missed" });
  if (o.fromEarlierPeriod) {
    chips.push({ kind: "earlier", text: `from ${formatDate(o.scheduledDate, { weekday: true })}`, title: "Scheduled in an earlier period" });
  }
  if (!done && o.state === "delayed") {
    const d = new Date(o.effectiveDeadlineUtc);
    chips.push({ kind: "delayed", text: `Delayed to ${weekdayShort(d)} ${formatTime(d)}`, title: o.delayCount > 1 ? `Delayed ${o.delayCount} times` : undefined });
  } else if (!done && (o.isOverdue || o.state === "overdue")) {
    chips.push({ kind: "overdue", text: "Overdue" });
  }
  if (!done && o.state !== "delayed" && o.state !== "skipped" && !o.fromEarlierPeriod && isSpecificDay(o)) {
    const d = parseDate(o.scheduledDate);
    chips.push({ kind: "day", text: o.section === "monthly" ? `${weekdayShort(d)} ${d.getDate()}` : weekdayShort(d) });
  }
  const due = !done && o.state !== "delayed" && o.state !== "skipped" ? dueChip(o, ctx) : null;
  if (due) chips.push(due);
  else if (!done && o.hasDueTime && o.state !== "delayed" && o.state !== "skipped") {
    chips.push({ kind: "time", text: formatTime(o.effectiveDeadlineUtc), title: "Due time" });
  }
  return chips;
}
