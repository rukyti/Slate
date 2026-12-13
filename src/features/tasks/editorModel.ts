// Pure form model for the task editor: draft <-> NewTask / TaskUpdate, weekday bitmasks,
// client-side validation. Rust re-validates everything; this only gives fast feedback.
import type { EditScope, Frequency, NewTask, Priority, ScheduleSpec, Section, Task, TaskUpdate } from "../../types";
import { parseDate, toDateString } from "../../utils/format";
import { addDays, nextMatchingDate, sectionForDue, weekStartOf } from "../schedule/scheduleModel";

export type MonthMode = "any" | "day" | "last";

export interface TaskDraft {
  title: string;
  notes: string;
  frequency: Frequency;
  /** Display section (equals frequency unless frequency is "once"). */
  section: Section;
  recurring: boolean;
  priority: Priority;
  categoryId: number | null;
  startDate: string;
  /** Bitmask, bit0 = Monday. */
  weekdays: number;
  monthMode: MonthMode;
  monthDay: number;
  dueDate: string;
  dueTime: string;
  reminderTime: string;
}

export interface DraftDefaults {
  section: Section;
  priority: Priority;
  recurring: boolean;
}

export const TITLE_MAX = 500;
export const NOTES_MAX = 10_000;

export const WEEKDAYS = [
  { bit: 0, short: "Mo", long: "Monday" },
  { bit: 1, short: "Tu", long: "Tuesday" },
  { bit: 2, short: "We", long: "Wednesday" },
  { bit: 3, short: "Th", long: "Thursday" },
  { bit: 4, short: "Fr", long: "Friday" },
  { bit: 5, short: "Sa", long: "Saturday" },
  { bit: 6, short: "Su", long: "Sunday" },
] as const;

/** Weekdays rotated so the configured week start (0 = Monday) comes first. */
export function orderedWeekdays(weekStart: number) {
  const s = ((weekStart % 7) + 7) % 7;
  return [...WEEKDAYS.slice(s), ...WEEKDAYS.slice(0, s)];
}

export function toggleWeekday(mask: number, bit: number): number {
  return mask ^ (1 << bit);
}

export function hasWeekday(mask: number, bit: number): boolean {
  return (mask & (1 << bit)) !== 0;
}

export function newDraft(d: DraftDefaults, initialDate?: string): TaskDraft {
  return {
    title: "", notes: "", frequency: d.section, section: d.section, recurring: d.recurring,
    priority: d.priority, categoryId: null, startDate: initialDate ?? "", weekdays: 0,
    monthMode: "any", monthDay: 1, dueDate: initialDate ?? "", dueTime: "", reminderTime: "",
  };
}

export function draftFromTask(t: Task): TaskDraft {
  const s = t.schedule;
  return {
    title: t.title, notes: t.notes, frequency: s.frequency, section: t.section,
    recurring: s.frequency === "once" ? false : s.recurring, priority: t.priority,
    categoryId: t.categoryId, startDate: s.startDate ?? "", weekdays: s.weekdays,
    monthMode: s.lastDayOfMonth ? "last" : s.monthDay != null ? "day" : "any",
    monthDay: s.monthDay ?? 1, dueDate: s.dueDate ?? "", dueTime: s.dueTime ?? "", reminderTime: s.reminderTime ?? "",
  };
}

/** Selecting a section in the quick segmented control: recurring tasks follow it. */
export function withSection(d: TaskDraft, section: Section): TaskDraft {
  return { ...d, section, frequency: d.frequency === "once" ? "once" : section };
}

export function withFrequency(d: TaskDraft, frequency: Frequency): TaskDraft {
  return { ...d, frequency, section: frequency === "once" ? d.section : frequency };
}

export function scheduleFromDraft(d: TaskDraft): ScheduleSpec {
  const once = d.frequency === "once";
  const monthly = d.frequency === "monthly";
  const usesWeekdays = d.frequency === "daily" || d.frequency === "weekly";
  return {
    frequency: d.frequency,
    recurring: once ? false : d.recurring,
    weekdays: usesWeekdays ? d.weekdays & 0x7f : 0,
    monthDay: monthly && d.monthMode === "day" ? d.monthDay : null,
    lastDayOfMonth: monthly && d.monthMode === "last",
    startDate: d.startDate || null,
    dueDate: once && d.dueDate ? d.dueDate : null,
    dueTime: d.dueTime || null,
    reminderTime: d.reminderTime || null,
  };
}

export function buildNewTask(d: TaskDraft): NewTask {
  return {
    title: d.title.trim(),
    notes: d.notes.trim(),
    section: d.section,
    priority: d.priority,
    categoryId: d.categoryId,
    schedule: scheduleFromDraft(d),
  };
}

function sameSchedule(a: ScheduleSpec, b: ScheduleSpec): boolean {
  return a.frequency === b.frequency && a.recurring === b.recurring && a.weekdays === b.weekdays
    && a.monthDay === b.monthDay && a.lastDayOfMonth === b.lastDayOfMonth && a.startDate === b.startDate
    && a.dueDate === b.dueDate && a.dueTime === b.dueTime && a.reminderTime === b.reminderTime;
}

/**
 * Partial update containing only changed fields. `this_occurrence` may only rename the occurrence.
 * Returns null when nothing changed.
 */
export function buildTaskUpdate(task: Task, d: TaskDraft, scope: EditScope, occurrenceId: number | null): TaskUpdate | null {
  const title = d.title.trim();
  const base: TaskUpdate = {
    taskId: task.id, scope, occurrenceId, title: null, notes: null, section: null, priority: null,
    categoryId: null, clearCategory: false, schedule: null,
  };
  if (scope === "this_occurrence") {
    if (title === task.title) return null;
    return { ...base, title };
  }
  const notes = d.notes.trim();
  const schedule = scheduleFromDraft(d);
  const u: TaskUpdate = {
    ...base,
    title: title !== task.title ? title : null,
    notes: notes !== task.notes ? notes : null,
    section: d.section !== task.section ? d.section : null,
    priority: d.priority !== task.priority ? d.priority : null,
    categoryId: d.categoryId !== task.categoryId && d.categoryId != null ? d.categoryId : null,
    clearCategory: d.categoryId == null && task.categoryId != null,
    schedule: sameSchedule(schedule, task.schedule) ? null : schedule,
  };
  const changed = u.title != null || u.notes != null || u.section != null || u.priority != null
    || u.categoryId != null || u.clearCategory || u.schedule != null;
  return changed ? u : null;
}

const TIME_RE = /^([01]\d|2[0-3]):[0-5]\d$/;
const DATE_RE = /^\d{4}-\d{2}-\d{2}$/;

export type DraftErrors = Partial<Record<"title" | "notes" | "monthDay" | "dueTime" | "reminderTime" | "startDate" | "dueDate", string>>;

export function validateDraft(d: TaskDraft): DraftErrors {
  const e: DraftErrors = {};
  const title = d.title.trim();
  if (!title) e.title = "Enter a title.";
  else if (title.length > TITLE_MAX) e.title = `Keep the title under ${TITLE_MAX} characters.`;
  if (d.notes.length > NOTES_MAX) e.notes = "Notes are too long.";
  if (d.frequency === "monthly" && d.monthMode === "day" && !(Number.isInteger(d.monthDay) && d.monthDay >= 1 && d.monthDay <= 31)) {
    e.monthDay = "Choose a day from 1 to 31.";
  }
  if (d.dueTime && !TIME_RE.test(d.dueTime)) e.dueTime = "Use a time like 14:30.";
  if (d.reminderTime && !TIME_RE.test(d.reminderTime)) e.reminderTime = "Use a time like 09:00.";
  if (d.startDate && !DATE_RE.test(d.startDate)) e.startDate = "Choose a valid date.";
  if (d.frequency === "once" && d.dueDate && !DATE_RE.test(d.dueDate)) e.dueDate = "Choose a valid date.";
  if (d.frequency === "once" && d.dueDate && d.startDate && d.dueDate < d.startDate) e.dueDate = "Due date is before the start date.";
  return e;
}

export const SECTION_LABELS: Record<Section, string> = { daily: "Daily", weekly: "Weekly", monthly: "Monthly" };
export const FREQUENCY_LABELS: Record<Frequency, string> = { daily: "Daily", weekly: "Weekly", monthly: "Monthly", once: "One-off" };
export const PRIORITY_LABELS: Record<Priority, string> = { low: "Low", normal: "Normal", high: "High", urgent: "Urgent" };
export const PRIORITIES: Priority[] = ["low", "normal", "high", "urgent"];
export const SECTIONS: Section[] = ["daily", "weekly", "monthly"];

// ---- due dates -----------------------------------------------------------------------------------

/** What the user explicitly chose, so automatic adjustments never override them. */
export interface DueIntent {
  /** The user picked a frequency (or is editing an existing recurring task). */
  frequencyChosen: boolean;
  /** The user picked the display section of a one-off. */
  sectionChosen: boolean;
  /** Recurrence settings before a due date turned the task into a one-off (restored when cleared). */
  autoOnceFrom: { frequency: Frequency; section: Section; recurring: boolean } | null;
}

export const SECTION_HINTS: Record<Section, string> = {
  daily: "Shows under Today",
  weekly: "Shows under This week",
  monthly: "Shows under This month & later",
};

/**
 * Sets (or clears) the due date. A due date on a task whose frequency the user hasn't chosen
 * turns it into a one-off, and a one-off's section follows the distance to the due date
 * (today → Daily, this week → Weekly, later → Monthly) unless the user picked a section.
 */
export function applyDueDate(d: TaskDraft, date: string, intent: DueIntent, today: string, weekStart: number): { draft: TaskDraft; intent: DueIntent } {
  let draft = { ...d, dueDate: date };
  let next = { ...intent };
  if (date) {
    if (draft.frequency !== "once" && !intent.frequencyChosen) {
      next.autoOnceFrom = { frequency: draft.frequency, section: draft.section, recurring: draft.recurring };
      draft = { ...draft, frequency: "once", recurring: false };
    }
    if (draft.frequency === "once" && !intent.sectionChosen && /^\d{4}-\d{2}-\d{2}$/.test(date)) {
      draft.section = sectionForDue(date, today, weekStart);
    }
  } else if (intent.autoOnceFrom && draft.frequency === "once") {
    draft = { ...draft, ...intent.autoOnceFrom };
    next.autoOnceFrom = null;
  }
  return { draft, intent: next };
}

function lastDayOfMonth(y: number, m: number): number { return new Date(y, m + 1, 0).getDate(); }

/**
 * The next date the draft would be due on, for the live schedule-conflict check. One-offs use
 * their due date; recurring tasks need a due time and use their next scheduled day.
 */
export function nextDueDate(d: TaskDraft, today: string, weekStart: number): string | null {
  if (d.frequency === "once") return /^\d{4}-\d{2}-\d{2}$/.test(d.dueDate) ? d.dueDate : null;
  if (!TIME_RE.test(d.dueTime)) return null;
  const from = d.startDate && d.startDate > today ? d.startDate : today;
  if (d.frequency === "daily") return nextMatchingDate(from, d.weekdays & 0x7f);
  if (d.frequency === "weekly") {
    return d.weekdays ? nextMatchingDate(from, d.weekdays & 0x7f) : addDays(weekStartOf(from, weekStart), 6);
  }
  const p = parseDate(from);
  const pick = (y: number, m: number) => {
    const last = lastDayOfMonth(y, m);
    const day = d.monthMode === "day" ? Math.min(Math.max(1, d.monthDay), last) : last;
    return toDateString(new Date(y, m, day));
  };
  const cand = pick(p.getFullYear(), p.getMonth());
  return cand >= from ? cand : pick(p.getFullYear(), p.getMonth() + 1);
}
