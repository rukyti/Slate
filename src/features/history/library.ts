// Pure helpers for the task library (history tables): query building and paging labels.
import type { Frequency, LibraryQuery, LibrarySort, Priority, StatusFilter } from "../../types";

export const PAGE_SIZE = 50;

export interface LibraryFilters {
  text: string;
  categoryId: number | null;
  frequency: Frequency | null;
  priority: Priority | null;
  scheduledFrom: string;
  scheduledTo: string;
  completedFrom: string;
  completedTo: string;
}

export interface SortState { key: LibrarySort | null; descending: boolean }

export function emptyFilters(text = ""): LibraryFilters {
  return { text, categoryId: null, frequency: null, priority: null, scheduledFrom: "", scheduledTo: "", completedFrom: "", completedTo: "" };
}

export function defaultSort(status: StatusFilter | null): SortState {
  return status === "completed" ? { key: "completed", descending: true } : { key: "scheduled", descending: true };
}

const orNull = (s: string) => (s.trim() === "" ? null : s.trim());

export function buildLibraryQuery(
  status: StatusFilter | null,
  f: LibraryFilters,
  sort: SortState,
  page: number,
  pageSize = PAGE_SIZE,
  taskId: number | null = null,
): LibraryQuery {
  return {
    text: orNull(f.text),
    categoryId: f.categoryId,
    frequency: f.frequency,
    status,
    priority: f.priority,
    scheduledFrom: orNull(f.scheduledFrom),
    scheduledTo: orNull(f.scheduledTo),
    completedFrom: orNull(f.completedFrom),
    completedTo: orNull(f.completedTo),
    taskId,
    sort: sort.key,
    descending: sort.descending,
    page: Math.max(0, page),
    pageSize,
  };
}

/** Clicking a header: same column toggles direction, a new column starts descending for dates/counts, ascending for text. */
export function nextSort(cur: SortState, key: LibrarySort): SortState {
  if (cur.key === key) return { key, descending: !cur.descending };
  return { key, descending: key !== "alphabetical" };
}

/** "Showing 1–50 of 312" */
export function pageLabel(page: number, pageSize: number, total: number): string {
  if (total === 0) return "No records";
  const from = page * pageSize + 1;
  const to = Math.min(total, (page + 1) * pageSize);
  return `Showing ${from}–${to} of ${total}`;
}

export function pageCount(total: number, pageSize: number): number {
  return Math.max(1, Math.ceil(total / pageSize));
}

export function activeFilterCount(f: LibraryFilters): number {
  return [f.categoryId != null, f.frequency, f.priority, f.scheduledFrom, f.scheduledTo, f.completedFrom, f.completedTo].filter(Boolean).length;
}

// ---- History view (Slate Retro)

/** History range keys: 7 days, 30 days or everything. */
export type HistoryRange = "7d" | "30d" | "all";
export const HISTORY_RANGES: { value: HistoryRange; label: string }[] = [
  { value: "7d", label: "7 days" },
  { value: "30d", label: "30 days" },
  { value: "all", label: "All time" },
];

/** First scheduled date covered by a range key ("" for all time). `today` is "YYYY-MM-DD". */
export function historyRangeFrom(range: HistoryRange, today: string): string {
  if (range === "all") return "";
  const [y, m, d] = today.split("-").map(Number);
  const dt = new Date(y, m - 1, d - (range === "7d" ? 6 : 29));
  const p = (n: number) => String(n).padStart(2, "0");
  return `${dt.getFullYear()}-${p(dt.getMonth() + 1)}-${p(dt.getDate())}`;
}

/** Status chips on the History view. `null` = All. */
export const HISTORY_CHIPS: { value: Extract<StatusFilter, "completed" | "missed" | "skipped" | "delayed"> | null; label: string }[] = [
  { value: null, label: "All" },
  { value: "completed", label: "Completed" },
  { value: "missed", label: "Missed" },
  { value: "skipped", label: "Skipped" },
  { value: "delayed", label: "Delayed" },
];

/** Consecutive runs of occurrences that share a scheduled date (keeps the server order). */
export function groupByDay<T extends { scheduledDate: string; state: string }>(items: T[]): { date: string; items: T[]; done: number }[] {
  const out: { date: string; items: T[]; done: number }[] = [];
  for (const o of items) {
    let g = out[out.length - 1];
    if (!g || g.date !== o.scheduledDate) { g = { date: o.scheduledDate, items: [], done: 0 }; out.push(g); }
    g.items.push(o);
    if (o.state === "completed") g.done++;
  }
  return out;
}

/** History NOTE column: skip reason, delays, late completion, archived task. */
export function historyNote(o: { skipReason: string | null; delayCount: number; completedLate: boolean; state: string; taskArchived: boolean }): string {
  const parts: string[] = [];
  if (o.skipReason) parts.push(`“${o.skipReason}”`);
  if (o.delayCount > 0) parts.push(o.delayCount === 1 ? "Delayed once" : `Delayed ${o.delayCount}×`);
  if (o.state === "completed" && o.completedLate) parts.push("Completed late");
  if (o.taskArchived) parts.push("Archived task");
  return parts.join(" · ");
}
