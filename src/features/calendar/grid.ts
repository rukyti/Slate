// Pure month-grid geometry shared by the calendar view and the overview month chart.
import { toDateString } from "../../utils/format";

export interface GridCell { date: string; day: number; inMonth: boolean }

/** Monday-based weekday index (0 = Monday … 6 = Sunday) of a local date. */
export function mondayIndex(d: Date): number { return (d.getDay() + 6) % 7; }

/**
 * Weeks of a month (1-12) as rows of 7 cells, padded with the adjacent months' days.
 * `weekStart` follows GeneralSettings.weekStart: 0 = Monday … 6 = Sunday.
 */
export function buildMonthGrid(year: number, month: number, weekStart: number): GridCell[][] {
  const first = new Date(year, month - 1, 1);
  const lead = (mondayIndex(first) - weekStart + 7) % 7;
  const daysInMonth = new Date(year, month, 0).getDate();
  const rows = Math.ceil((lead + daysInMonth) / 7);
  const weeks: GridCell[][] = [];
  for (let r = 0; r < rows; r++) {
    const week: GridCell[] = [];
    for (let c = 0; c < 7; c++) {
      const d = new Date(year, month - 1, 1 - lead + r * 7 + c);
      week.push({ date: toDateString(d), day: d.getDate(), inMonth: d.getMonth() === month - 1 });
    }
    weeks.push(week);
  }
  return weeks;
}

/** Short weekday header labels starting at `weekStart` (0 = Monday). */
export function weekdayHeaders(weekStart: number, style: "short" | "narrow" | "long" = "short"): string[] {
  const out: string[] = [];
  for (let i = 0; i < 7; i++) {
    // 2024-01-01 was a Monday.
    out.push(new Date(2024, 0, 1 + ((weekStart + i) % 7)).toLocaleDateString(undefined, { weekday: style }));
  }
  return out;
}

export function addMonths(year: number, month: number, delta: number): { year: number; month: number } {
  const idx = year * 12 + (month - 1) + delta;
  return { year: Math.floor(idx / 12), month: (idx % 12) + 1 };
}

export function monthTitle(year: number, month: number): string {
  return new Date(year, month - 1, 1).toLocaleDateString(undefined, { month: "long", year: "numeric" });
}
