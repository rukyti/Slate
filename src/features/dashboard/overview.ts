// Overview helpers: range keys, the pixel date-range caption, stat explanations, activity
// phrasing (task detail panel), daily-completion chart buckets and the "Coming up" days.
import type { ActivityEvent, DayStat, Occurrence, RangePreset, ScheduleBlock, StatsRange, WidgetView } from "../../types";
import { formatDate, formatDateTime, formatTime, parseDate, toDateString } from "../../utils/format";
import { OUTCOME_LABEL, PRIORITY_LABEL } from "../history/labels";
import type { Outcome, Priority } from "../../types";

/** Range keys: 7 days, 30 days and Year are the segmented control; 90 days sits in "Other range". */
export type RangeKey = "7d" | "30d" | "90d" | "year";
export const RANGE_KEYS: { value: RangeKey; label: string }[] = [
  { value: "7d", label: "7 days" },
  { value: "30d", label: "30 days" },
  { value: "year", label: "Year" },
];

/** Less common ranges, offered in the small "Other range" menu. */
export const OTHER_RANGES: { value: "90d" | Exclude<RangePreset, "last7_days" | "last30_days" | "current_year">; label: string }[] = [
  { value: "90d", label: "90 days" },
  { value: "today", label: "Today" },
  { value: "yesterday", label: "Yesterday" },
  { value: "current_week", label: "This week" },
  { value: "current_month", label: "This month" },
  { value: "custom", label: "Custom range" },
];

export function addDays(date: string, n: number): string {
  const d = parseDate(date);
  d.setDate(d.getDate() + n);
  return toDateString(d);
}

/** Stats range for a range key; `today` is the local calendar date "YYYY-MM-DD". */
export function rangeForKey(key: RangeKey, today: string): StatsRange {
  switch (key) {
    case "7d": return { preset: "last7_days", from: null, to: null };
    case "30d": return { preset: "last30_days", from: null, to: null };
    case "90d": return { preset: "custom", from: addDays(today, -89), to: today };
    case "year": return { preset: "current_year", from: null, to: null };
  }
}

const RATE_RULES =
  "Skipped and missed occurrences count as not completed. Cancelled occurrences (archived tasks) are excluded. Future occurrences that have not been generated yet are excluded.";

/** Exact explanations shown in each stat's info tooltip. */
export const STAT_INFO = {
  scheduled: "Eligible scheduled occurrences whose original scheduled date falls in the range. Cancelled occurrences (archived tasks) and future, not-yet-generated occurrences are excluded. Ongoing periods are provisional.",
  completed: "Scheduled occurrences in the range that were completed, counted in their original scheduled period. On time = completed by the effective deadline; late = completed after it. A delayed-then-completed task counts once, in its original period.",
  missed: "Occurrences whose period ended without being completed, skipped or validly delayed. Missed counts as not completed.",
  skipped: "Occurrences skipped on purpose (with an optional reason). Skipped counts as not completed in the completion rate.",
  delayed: "Occurrences in the range that were delayed at least once. Delays are tracked separately and are not extra tasks; the second number counts individual delay events.",
  overdue: "Pending occurrences that are past their effective deadline right now. This does not depend on the selected range.",
  rate: `Completion rate = completed ÷ eligible scheduled occurrences × 100. ${RATE_RULES} Ongoing periods are provisional.`,
  currentStreak: "Consecutive closed productivity days, up to the most recent one, where every occurrence due that day was completed by its effective deadline. Days with nothing scheduled are neutral: they neither extend nor break a streak.",
  longestStreak: "The longest run of closed productivity days where every occurrence due that day was completed by its effective deadline. Days with nothing scheduled are neutral.",
  streak: "Current streak: consecutive closed productivity days, up to the most recent one, where every occurrence due that day was completed by its effective deadline. Days with nothing scheduled are neutral: they neither extend nor break a streak. Best: the longest such run.",
} as const;

function str(v: unknown): string | null { return typeof v === "string" && v.length > 0 ? v : null; }

/** Formats a target instant: "Tue 09:00" within the coming week, otherwise date + time. */
export function formatWhen(iso: string, now = new Date()): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const diffDays = (d.getTime() - now.getTime()) / 86_400_000;
  if (diffDays > -1 && diffDays < 6) return `${d.toLocaleDateString(undefined, { weekday: "short" })} ${formatTime(d)}`;
  return formatDateTime(iso);
}

function delayTarget(e: ActivityEvent): string | null {
  const p = e.payload ?? {};
  return str(p.to) ?? str(p.untilUtc) ?? str(p.until_utc) ?? str(p.toUtc) ?? str(p.to_utc);
}

/** Readable activity line (without the trailing time). Titles are plain text. */
export function describeEvent(e: ActivityEvent, now = new Date()): string {
  const t = `‘${e.title}’`;
  const p = e.payload ?? {};
  switch (e.kind) {
    case "created": return `Created ${t}`;
    case "edited": return `Edited ${t}`;
    case "schedule_changed": return `Changed the schedule of ${t}`;
    case "completed": return `Completed ${t}`;
    case "uncompleted": return `Marked ${t} as not completed`;
    case "skipped": {
      const reason = str(p.reason);
      return reason ? `Skipped ${t}: ${reason}` : `Skipped ${t}`;
    }
    case "unskipped": return `Undid skip of ${t}`;
    case "delayed": {
      const to = delayTarget(e);
      return to ? `Delayed ${t} to ${formatWhen(to, now)}` : `Delayed ${t}`;
    }
    case "delay_undone": return `Undid delay of ${t}`;
    case "missed": return `Missed ${t}`;
    case "cancelled": return `Cancelled ${t}`;
    case "priority_changed": {
      const to = str(p.to);
      return to && to in PRIORITY_LABEL ? `Changed priority of ${t} to ${PRIORITY_LABEL[to as Priority]}` : `Changed priority of ${t}`;
    }
    case "archived": return `Archived ${t}`;
    case "restored": return `Restored ${t}`;
    case "corrected": {
      const to = str(p.to) ?? str(p.outcome);
      return to && to in OUTCOME_LABEL ? `Corrected ${t} to ${OUTCOME_LABEL[to as Outcome]}` : `Corrected record of ${t}`;
    }
  }
  return t;
}

/** Event time: "14:02" for today, otherwise "12 Dec, 14:02". */
export function eventTime(iso: string, now = new Date()): string {
  return toDateString(new Date(iso)) === toDateString(now) ? formatTime(iso) : `${formatDate(iso)}, ${formatTime(iso)}`;
}

/** Pixel date-range caption: "6–12 DEC 2026", "28 NOV – 4 DEC 2026", "12 DEC 2026". */
export function rangeCaption(from: string, to: string): string {
  const a = parseDate(from);
  const b = parseDate(to);
  const mon = (d: Date) => d.toLocaleDateString("en-GB", { month: "short" }).replace(".", "").toUpperCase().slice(0, 3);
  if (from === to) return `${b.getDate()} ${mon(b)} ${b.getFullYear()}`;
  if (a.getFullYear() !== b.getFullYear()) return `${a.getDate()} ${mon(a)} ${a.getFullYear()} – ${b.getDate()} ${mon(b)} ${b.getFullYear()}`;
  if (a.getMonth() !== b.getMonth()) return `${a.getDate()} ${mon(a)} – ${b.getDate()} ${mon(b)} ${b.getFullYear()}`;
  return `${a.getDate()}–${b.getDate()} ${mon(b)} ${b.getFullYear()}`;
}

/** "Also 5 skipped, 2 delayed and 4 still open." */
export function alsoLine(s: { skipped: number; delayed: number; pending: number }): string {
  return `Also ${s.skipped} skipped, ${s.delayed} delayed and ${s.pending} still open.`;
}

/** Rate as "55%" (no space, LCD readout); "–" when nothing was scheduled. */
export function lcdPct(rate: number | null): string {
  return rate == null ? "–" : `${Math.round(rate)}%`;
}

/** A column of the daily completion chart: one day, or a week/month for long ranges. */
export interface Bucket {
  key: string;
  label: string;
  /** Full description for assistive tech. */
  title: string;
  scheduled: number;
  completed: number;
  missed: number;
  skipped: number;
  pending: number;
  provisional: boolean;
  current: boolean;
}

function emptyBucket(key: string, label: string, title: string): Bucket {
  return { key, label, title, scheduled: 0, completed: 0, missed: 0, skipped: 0, pending: 0, provisional: false, current: false };
}

function addDay(b: Bucket, d: DayStat, today: string) {
  b.scheduled += d.scheduled;
  b.completed += d.completed;
  b.missed += d.missed;
  b.skipped += d.skipped;
  b.pending += d.pending;
  b.provisional ||= d.provisional;
  b.current ||= d.date === today;
}

/** Daily columns for ≤ 31 days, weekly for ≤ 120 days, monthly beyond that. */
export function chartBuckets(days: DayStat[], today: string): { unit: "day" | "week" | "month"; buckets: Bucket[] } {
  if (days.length <= 31) {
    return {
      unit: "day",
      buckets: days.map((d) => {
        const date = parseDate(d.date);
        const b = emptyBucket(d.date, `${date.toLocaleDateString(undefined, { weekday: "short" })} ${date.getDate()}`, formatDate(d.date, { weekday: true }));
        addDay(b, d, today);
        return b;
      }),
    };
  }
  const out: Bucket[] = [];
  if (days.length <= 120) {
    for (let i = 0; i < days.length; i += 7) {
      const chunk = days.slice(i, i + 7);
      const first = chunk[0].date;
      const last = chunk[chunk.length - 1].date;
      const b = emptyBucket(first, formatDate(first), `${formatDate(first)} – ${formatDate(last)}`);
      chunk.forEach((d) => addDay(b, d, today));
      out.push(b);
    }
    return { unit: "week", buckets: out };
  }
  for (const d of days) {
    const key = d.date.slice(0, 7);
    let b = out[out.length - 1];
    if (!b || b.key !== key) {
      const m = parseDate(`${key}-01`);
      b = emptyBucket(key, m.toLocaleDateString(undefined, { month: "short" }), m.toLocaleDateString(undefined, { month: "long", year: "numeric" }));
      out.push(b);
    }
    addDay(b, d, today);
  }
  return { unit: "month", buckets: out };
}

export function describeBucket(b: Bucket): string {
  const parts = [`${b.completed} of ${b.scheduled} completed`];
  if (b.missed) parts.push(`${b.missed} missed`);
  if (b.skipped) parts.push(`${b.skipped} skipped`);
  if (b.pending) parts.push(`${b.pending} open`);
  return `${b.title}: ${parts.join(", ")}${b.provisional ? " (so far)" : ""}`;
}

export interface UpcomingDay {
  date: string;
  label: string;
  tasks: Occurrence[];
  blocks: ScheduleBlock[];
}

const OPEN_STATES = new Set(["pending", "overdue", "delayed"]);

/** The day a task is due. Without a due time the deadline is the next day's reset (e.g. 04:00),
 *  so the day before it counts; never earlier than the last day of its period (periodEnd is
 *  exclusive). */
function dueDay(o: Occurrence): string {
  const at = toDateString(new Date(o.effectiveDeadlineUtc));
  if (o.hasDueTime) return at;
  const before = addDays(at, -1);
  const last = addDays(o.periodEnd, -1);
  return before > last ? before : last;
}

/**
 * The next `count` days starting today: open tasks placed on the local day of their deadline
 * (anything overdue lands on today), and schedule blocks on their own date. Tasks due after
 * the last day are counted in `later`.
 */
export function upcomingDays(view: WidgetView, blocks: ScheduleBlock[], today: string, count = 7): { days: UpcomingDay[]; later: number } {
  const days: UpcomingDay[] = [];
  for (let i = 0; i < count; i++) {
    const date = addDays(today, i);
    const label = i === 0 ? "Today" : i === 1 ? "Tomorrow" : formatDate(date, { weekday: true });
    days.push({ date, label, tasks: [], blocks: [] });
  }
  const byDate = new Map(days.map((d) => [d.date, d]));
  const seen = new Set<number>();
  let later = 0;
  for (const sec of view.sections) {
    for (const o of [...sec.overdue, ...sec.items]) {
      if (seen.has(o.id) || !OPEN_STATES.has(o.state)) continue;
      seen.add(o.id);
      const due = dueDay(o);
      const day = due < today ? days[0] : byDate.get(due);
      if (day) day.tasks.push(o);
      else later++;
    }
  }
  for (const b of blocks) byDate.get(b.date)?.blocks.push(b);
  for (const d of days) {
    d.tasks.sort((a, b) => a.effectiveDeadlineUtc.localeCompare(b.effectiveDeadlineUtc));
    d.blocks.sort((a, b) => a.start.localeCompare(b.start));
  }
  return { days, later };
}
