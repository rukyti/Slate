// Pure helpers for the personal schedule: ISO-week dates, block validation, week-grid layout,
// deadline placement and due-date helpers used by the task editor and the widget.
import type { BlockInput, Conflict, EventColor, Occurrence, ScheduleBlock, Section, TemplateBlock, WeekSchedule } from "../../types";
import { parseDate, toDateString } from "../../utils/format";

export const DAY_MIN = 24 * 60;
export const LABEL_MAX = 60;
export const WEEKDAY_SHORT = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] as const;
export const WEEKDAY_LONG = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"] as const;

const TIME_RE = /^([01]\d|2[0-3]):[0-5]\d$/;

// ---- event colours ----------------------------------------------------------------------------

/** Event colours in picker order; `swatch` is the block fill, `edge` its left border. */
export const EVENT_COLORS: { value: EventColor; label: string; swatch: string; edge: string }[] = [
  { value: "slate", label: "Slate", swatch: "var(--scr-3)", edge: "var(--ink)" },
  { value: "pink", label: "Pink", swatch: "#F2C9D8", edge: "#B0476F" },
  { value: "blue", label: "Blue", swatch: "#C6DAF2", edge: "#3E6EA8" },
  { value: "green", label: "Green", swatch: "#CBE5C4", edge: "#4A8A3E" },
  { value: "yellow", label: "Yellow", swatch: "#F4E3A6", edge: "#9C7A12" },
  { value: "purple", label: "Purple", swatch: "#DCCDF0", edge: "#6E4FA3" },
  { value: "orange", label: "Orange", swatch: "#F5D2B3", edge: "#B0601E" },
];

export function eventColor(c: EventColor | null | undefined) {
  return EVENT_COLORS.find((e) => e.value === c) ?? EVENT_COLORS[0];
}

// ---- dates -------------------------------------------------------------------------------------

export function addDays(date: string, n: number): string {
  const d = parseDate(date);
  d.setDate(d.getDate() + n);
  return toDateString(d);
}

/** Whole days from `a` to `b` (both "YYYY-MM-DD"); DST-safe. */
export function daysBetween(a: string, b: string): number {
  const pa = parseDate(a), pb = parseDate(b);
  return Math.round((Date.UTC(pb.getFullYear(), pb.getMonth(), pb.getDate()) - Date.UTC(pa.getFullYear(), pa.getMonth(), pa.getDate())) / 86_400_000);
}

/** Monday-based weekday (0 = Monday … 6 = Sunday) of a date string. */
export function weekdayOf(date: string): number {
  return (parseDate(date).getDay() + 6) % 7;
}

/** ISO Monday of the week containing `date`. */
export function isoMonday(date: string): string {
  return addDays(date, -weekdayOf(date));
}

/** First day of the week containing `date` for a configured week start (0 = Monday). */
export function weekStartOf(date: string, weekStart: number): string {
  return addDays(date, -((weekdayOf(date) - weekStart + 7) % 7));
}

export function todayString(): string { return toDateString(new Date()); }

/** "today", "tomorrow", "in 20 days", "3 days ago". */
export function relativeDays(date: string, today: string): string {
  const n = daysBetween(today, date);
  if (n === 0) return "today";
  if (n === 1) return "tomorrow";
  if (n === -1) return "yesterday";
  return n > 0 ? `in ${n} days` : `${-n} days ago`;
}

// ---- times -------------------------------------------------------------------------------------

export function isTime(t: string): boolean { return TIME_RE.test(t); }

export function toMinutes(t: string): number {
  const [h, m] = t.split(":").map(Number);
  return h * 60 + m;
}

export function isOvernight(start: string, end: string): boolean {
  return isTime(start) && isTime(end) && toMinutes(end) < toMinutes(start);
}

// ---- blocks ------------------------------------------------------------------------------------

/** True for a one-off event on a date (laid over the week, never part of its weekly blocks). */
export function isDated(b: ScheduleBlock | TemplateBlock | BlockInput): b is ScheduleBlock {
  return "eventId" in b && b.eventId != null;
}

/** Weekly blocks as editor rows; one-off dated events are left out. */
export function toInputs(blocks: (ScheduleBlock | TemplateBlock | BlockInput)[]): BlockInput[] {
  return blocks.filter((b) => !isDated(b)).map((b) => ({ weekday: b.weekday, start: b.start, end: b.end, label: b.label, color: b.color ?? "slate" }));
}

export function sortInputs(blocks: BlockInput[]): BlockInput[] {
  return [...blocks].sort((a, b) => a.weekday - b.weekday || a.start.localeCompare(b.start) || a.label.localeCompare(b.label));
}

/** One block per selected weekday (bit0 = Monday): the "Add event" helper. */
export function shiftBlocks(weekdayMask: number, start: string, end: string, label: string, color: EventColor = "slate"): BlockInput[] {
  const out: BlockInput[] = [];
  for (let wd = 0; wd < 7; wd++) if (weekdayMask & (1 << wd)) out.push({ weekday: wd, start, end, label: label.trim(), color });
  return out;
}

export type BlockErrors = Record<number, string>;

/** A one-off event in the week editor: `eventId` null until it is saved. */
export interface DatedEvent { eventId: number | null; date: string; start: string; end: string; label: string; color: EventColor }

export function toDatedEvents(blocks: ScheduleBlock[]): DatedEvent[] {
  return blocks.filter(isDated).map((b) => ({ eventId: b.eventId, date: b.date, start: b.start, end: b.end, label: b.label, color: b.color ?? "slate" }));
}

/** Client-side validation; Rust re-validates. Returns errors keyed by row index. */
export function validateBlocks(blocks: BlockInput[]): BlockErrors {
  const e: BlockErrors = {};
  blocks.forEach((b, i) => {
    if (!b.label.trim()) e[i] = "Enter a label.";
    else if (b.label.trim().length > LABEL_MAX) e[i] = `Keep the label under ${LABEL_MAX} characters.`;
    else if (!isTime(b.start) || !isTime(b.end)) e[i] = "Use times like 09:00.";
    else if (b.start === b.end) e[i] = "End time must differ from the start time.";
    else if (!(Number.isInteger(b.weekday) && b.weekday >= 0 && b.weekday <= 6)) e[i] = "Choose a day.";
  });
  return e;
}

export function sourceLabel(w: WeekSchedule): string {
  switch (w.source) {
    case "default": return `Using default template ‘${w.templateName ?? "Default"}’`;
    case "template": return w.templateName ? `From template ‘${w.templateName}’` : "From a template";
    case "custom": return "Custom week";
    default: return "No schedule";
  }
}

// ---- week grid layout --------------------------------------------------------------------------

export interface Segment {
  key: string;
  day: number;
  startMin: number;
  endMin: number;
  label: string;
  start: string;
  end: string;
  color: EventColor;
  /** Continues past midnight into the next day. */
  continuesNext: boolean;
  /** Continued from the previous day (overnight block). */
  continuedFrom: boolean;
  /** Id of the one-off dated event this segment belongs to, if any. */
  eventId: number | null;
  lane: number;
  lanes: number;
}

export interface WeekLayout {
  startHour: number;
  endHour: number;
  segments: Segment[];
}

/**
 * Splits blocks into per-day segments (overnight blocks continue on the next day; pass the
 * previous Sunday's blocks too so a Sunday-night event shows on Monday), assigns
 * side-by-side lanes for overlaps and picks the visible hour range (06:00–22:00, expanded to
 * fit anything earlier or later).
 */
export function layoutWeek(monday: string, blocks: ScheduleBlock[], minStartHour = 6, minEndHour = 22): WeekLayout {
  const segs: Omit<Segment, "lane" | "lanes">[] = [];
  blocks.forEach((b, i) => {
    const day = daysBetween(monday, b.date);
    if (!isTime(b.start) || !isTime(b.end)) return;
    const s = toMinutes(b.start), e = toMinutes(b.end);
    const overnight = e <= s;
    const base = { label: b.label, start: b.start, end: b.end, color: b.color ?? "slate", eventId: b.eventId ?? null };
    if (day >= 0 && day <= 6) {
      segs.push({ ...base, key: `${i}a`, day, startMin: s, endMin: overnight ? DAY_MIN : e, continuesNext: overnight && e > 0, continuedFrom: false });
    }
    if (overnight && e > 0 && day + 1 >= 0 && day + 1 <= 6) {
      segs.push({ ...base, key: `${i}b`, day: day + 1, startMin: 0, endMin: e, continuesNext: false, continuedFrom: true });
    }
  });
  const out: Segment[] = [];
  for (let d = 0; d < 7; d++) {
    const day = segs.filter((s) => s.day === d).sort((a, b) => a.startMin - b.startMin || b.endMin - a.endMin);
    const laneEnds: number[] = [];
    const placed = day.map((s) => {
      let lane = laneEnds.findIndex((end) => end <= s.startMin);
      if (lane < 0) { lane = laneEnds.length; laneEnds.push(s.endMin); } else laneEnds[lane] = s.endMin;
      return { ...s, lane, lanes: 1 };
    });
    for (const p of placed) p.lanes = Math.max(1, laneEnds.length);
    out.push(...placed);
  }
  const earliest = out.reduce((m, s) => Math.min(m, s.startMin), minStartHour * 60);
  const latest = out.reduce((m, s) => Math.max(m, s.endMin), minEndHour * 60);
  return { startHour: Math.floor(earliest / 60), endHour: Math.ceil(latest / 60), segments: out };
}

// ---- deadlines ---------------------------------------------------------------------------------

/** Productivity date an occurrence is due on (date-only deadlines sit at the next day's reset). */
export function dueProductivityDate(o: Occurrence, resetTime = "00:00"): string {
  const reset = isTime(resetTime) ? toMinutes(resetTime) : 0;
  const t = new Date(o.effectiveDeadlineUtc).getTime() - reset * 60_000 - (o.hasDueTime ? 0 : 60_000);
  return toDateString(new Date(t));
}

/** One-off tasks whose deadline is an explicit due date/time (not just "end of section period"). */
export function hasExplicitDue(o: Occurrence, resetTime = "00:00"): boolean {
  if (o.frequency !== "once") return false;
  if (o.hasDueTime) return true;
  // periodEnd is exclusive; without a due date the deadline is the end of the section period.
  return dueProductivityDate(o, resetTime) !== addDays(o.periodEnd, -1);
}

export function seriousConflicts(cs: Conflict[] | undefined | null): Conflict[] {
  return (cs ?? []).filter((c) => c.kind === "overlaps" || c.kind === "tight");
}

export interface DeadlineMark { occ: Occurrence; day: number; minute: number | null; conflict: boolean }

/** Places deadlines in the week grid: timed ones at their local wall-clock time, date-only ones in the day strip. */
export function placeDeadlines(monday: string, deadlines: Occurrence[], resetTime = "00:00"): DeadlineMark[] {
  const out: DeadlineMark[] = [];
  for (const o of deadlines) {
    let day: number, minute: number | null = null;
    if (o.hasDueTime) {
      const d = new Date(o.effectiveDeadlineUtc);
      day = daysBetween(monday, toDateString(d));
      minute = d.getHours() * 60 + d.getMinutes();
    } else {
      day = daysBetween(monday, dueProductivityDate(o, resetTime));
    }
    if (day < 0 || day > 6) continue;
    out.push({ occ: o, day, minute, conflict: seriousConflicts(o.conflicts).length > 0 });
  }
  return out;
}

// ---- typed dates -------------------------------------------------------------------------------

const MONTHS = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
const MONTH_SHORT = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** Month index (0-11) for "dec", "december", "sept"…; -1 when it isn't one. */
function monthOf(word: string): number {
  return word.length < 3 ? -1 : MONTHS.findIndex((m) => m.startsWith(word));
}

/** "YYYY-MM-DD" when y/m/d is a real date, else null. `m` is 0-11. */
function ymd(y: number, m: number, d: number): string | null {
  const t = new Date(y, m, d);
  return t.getFullYear() === y && t.getMonth() === m && t.getDate() === d ? toDateString(t) : null;
}

/** First date on or after `today` with this day (and month, if given); skips short months. */
function nextDate(today: string, day: number, month?: number): string | null {
  const t = parseDate(today);
  for (let i = 0; i < 12 * 8; i++) {
    const at = new Date(t.getFullYear(), t.getMonth() + i, 1);
    if (month != null && at.getMonth() !== month) continue;
    const d = ymd(at.getFullYear(), at.getMonth(), day);
    if (d && d >= today) return d;
  }
  return null;
}

/**
 * Reads a typed day so nobody has to look up which weekday a date falls on: "16", "16th",
 * "16 dec", "dec 16", "december 16th", "16/12" or "16.12" (day first; "12/16" is read the other way
 * round when only that makes sense), "2026-12-16", "today", "tomorrow". A date without a
 * year resolves to the next matching date on or after `today`. Returns "YYYY-MM-DD" or null.
 */
export function parseDayInput(text: string, today: string): string | null {
  const s = text.trim().toLowerCase().replace(/,|\.(?= |$)/g, " ").replace(/\s+/g, " ").trim();
  if (s === "today") return today;
  if (s === "tomorrow") return addDays(today, 1);
  let m = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(s);
  if (m) return ymd(+m[1], +m[2] - 1, +m[3]);
  const year = (y: string | undefined) => (y ? (y.length === 2 ? 2000 + +y : +y) : undefined);
  const pick = (day: number, month: number, y?: number) => (y != null ? ymd(y, month, day) : nextDate(today, day, month));
  m = /^(\d{1,2})(?:st|nd|rd|th)?$/.exec(s);
  if (m) return nextDate(today, +m[1]);
  m = /^(\d{1,2})(?:st|nd|rd|th)? (?:of )?([a-z]+)(?: (\d{4}))?$/.exec(s);
  if (m && monthOf(m[2]) >= 0) return pick(+m[1], monthOf(m[2]), year(m[3]));
  m = /^([a-z]+) (\d{1,2})(?:st|nd|rd|th)?(?: (\d{4}))?$/.exec(s);
  if (m && monthOf(m[1]) >= 0) return pick(+m[2], monthOf(m[1]), year(m[3]));
  m = /^(\d{1,2})[/.-](\d{1,2})(?:[/.-](\d{4}|\d{2}))?$/.exec(s);
  if (m) {
    let [d, mo] = [+m[1], +m[2]];
    if (mo > 12 && d <= 12) [d, mo] = [mo, d];
    return mo >= 1 && mo <= 12 ? pick(d, mo - 1, year(m[3])) : null;
  }
  return null;
}

/** "Wed 16 Dec 2026": unambiguous whatever the date-format setting. */
export function formatDayPreview(date: string): string {
  const d = parseDate(date);
  return `${WEEKDAY_SHORT[weekdayOf(date)]} ${d.getDate()} ${MONTH_SHORT[d.getMonth()]} ${d.getFullYear()}`;
}

// ---- task editor helpers -----------------------------------------------------------------------

/** Display section picked from how far away a one-off due date is. */
export function sectionForDue(dueDate: string, today: string, weekStart = 0): Section {
  if (dueDate <= today) return "daily";
  const weekEnd = addDays(weekStartOf(today, weekStart), 6);
  return dueDate <= weekEnd ? "weekly" : "monthly";
}

/** Next date on or after `today` whose Monday-based weekday is in the mask (0 = any day). */
export function nextMatchingDate(today: string, mask: number): string {
  if (!mask) return today;
  for (let i = 0; i < 7; i++) {
    const d = addDays(today, i);
    if (mask & (1 << weekdayOf(d))) return d;
  }
  return today;
}
