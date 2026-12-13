// Locale-aware date/time formatting honouring the user's time/date format settings.
import type { DateFormat, TimeFormat } from "../types";

export interface FormatPrefs { time: TimeFormat; date: DateFormat }
let prefs: FormatPrefs = { time: "system", date: "system" };
export function setFormatPrefs(p: FormatPrefs) { prefs = p; }

/** Parse "YYYY-MM-DD" as a local calendar date (no timezone shift). */
export function parseDate(d: string): Date {
  const [y, m, day] = d.split("-").map(Number);
  return new Date(y, m - 1, day);
}

export function toDateString(d: Date): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

export function formatTime(iso: string | Date): string {
  const d = typeof iso === "string" ? new Date(iso) : iso;
  const hour12 = prefs.time === "system" ? undefined : prefs.time === "h12";
  return d.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit", hour12 });
}

/** Short date like "12 Dec" / "Dec 12" / "2026-12-12". */
export function formatDate(d: string | Date, opts: { weekday?: boolean; year?: boolean } = {}): string {
  const date = typeof d === "string" ? (d.length === 10 ? parseDate(d) : new Date(d)) : d;
  const p = (n: number) => String(n).padStart(2, "0");
  const wd = opts.weekday ? date.toLocaleDateString(undefined, { weekday: "short" }) + " " : "";
  switch (prefs.date) {
    case "ymd": return wd + `${date.getFullYear()}-${p(date.getMonth() + 1)}-${p(date.getDate())}`;
    case "dmy": return wd + `${date.getDate()} ${date.toLocaleDateString(undefined, { month: "short" })}${opts.year ? " " + date.getFullYear() : ""}`;
    case "mdy": return wd + `${date.toLocaleDateString(undefined, { month: "short" })} ${date.getDate()}${opts.year ? ", " + date.getFullYear() : ""}`;
    default:
      return date.toLocaleDateString(undefined, { weekday: opts.weekday ? "short" : undefined, day: "numeric", month: "short", year: opts.year ? "numeric" : undefined });
  }
}

/** Long heading date, e.g. "Saturday, 12 December". */
export function formatLongDate(d: string | Date): string {
  const date = typeof d === "string" ? parseDate(d) : d;
  if (prefs.date === "ymd") return date.toLocaleDateString(undefined, { weekday: "long" }) + ", " + toDateString(date);
  return date.toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" });
}

export function formatDateTime(iso: string): string { return `${formatDate(iso)}, ${formatTime(iso)}`; }

/** Relative description for deadlines: "in 2 h", "3 h ago", "tomorrow". */
export function relativeTo(iso: string, now = new Date()): string {
  const diffMin = Math.round((new Date(iso).getTime() - now.getTime()) / 60000);
  const abs = Math.abs(diffMin);
  const unit = abs < 60 ? `${abs} min` : abs < 48 * 60 ? `${Math.round(abs / 60)} h` : `${Math.round(abs / 1440)} d`;
  return diffMin >= 0 ? `in ${unit}` : `${unit} ago`;
}

/** Format a wall-clock "HH:MM" string per the time-format preference (e.g. "17:00" / "5:00 PM"). */
export function formatHm(hm: string): string {
  const [h, m] = hm.split(":").map(Number);
  if (!Number.isFinite(h) || !Number.isFinite(m)) return hm;
  if (prefs.time === "h24") return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}`;
  return formatTime(new Date(2024, 0, 1, h, m));
}

/** "Work 09:00–17:00". */
export function formatBlock(b: { label: string; start: string; end: string }): string {
  return `${b.label} ${formatHm(b.start)}–${formatHm(b.end)}`;
}

/** Like formatBlock, but an overnight event carried over from the day before reads "until 09:00". */
export function formatBlockOn(b: { label: string; start: string; end: string; date: string }, day: string): string {
  return b.date < day ? `${b.label} until ${formatHm(b.end)}` : formatBlock(b);
}
