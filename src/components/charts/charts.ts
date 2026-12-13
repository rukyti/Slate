// Pure helpers for the lightweight SVG charts.
import type { DayStat } from "../../types";

/** Heat level 0-4. 0 = nothing scheduled (neutral), 1 = <25 %, 2 = <50 %, 3 = <75 %, 4 = ≥75 %. */
export type HeatLevel = 0 | 1 | 2 | 3 | 4;

export function heatLevel(d: Pick<DayStat, "scheduled" | "rate">): HeatLevel {
  if (d.scheduled === 0 || d.rate == null) return 0;
  if (d.rate < 25) return 1;
  if (d.rate < 50) return 2;
  if (d.rate < 75) return 3;
  return 4;
}

export const HEAT_LEGEND: { level: HeatLevel; label: string }[] = [
  { level: 0, label: "Nothing scheduled" },
  { level: 1, label: "Under 25 %" },
  { level: 2, label: "25–49 %" },
  { level: 3, label: "50–74 %" },
  { level: 4, label: "75 % or more" },
];

export function pct(rate: number | null): string {
  return rate == null ? "–" : `${Math.round(rate)} %`;
}

/** Stacked segments for one day's bar, bottom to top; zero-value segments are omitted. */
export interface Segment { kind: "completed" | "missed" | "skipped" | "pending"; value: number }
export function daySegments(d: DayStat): Segment[] {
  const segs: Segment[] = [
    { kind: "completed", value: d.completed },
    { kind: "missed", value: d.missed },
    { kind: "skipped", value: d.skipped },
    { kind: "pending", value: d.pending },
  ];
  return segs.filter((s) => s.value > 0);
}

/** "Nice" axis maximum ≥ v (1, 2, 5 × 10^n). */
export function niceMax(v: number): number {
  if (v <= 0) return 1;
  const p = Math.pow(10, Math.floor(Math.log10(v)));
  for (const m of [1, 2, 5, 10]) if (m * p >= v) return m * p;
  return 10 * p;
}
