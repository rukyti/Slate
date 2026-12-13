// Pure helpers for drag-and-drop / keyboard reordering within a widget section.
import type { Occurrence } from "../../types";

/** Move arr[from] so that it ends up at index `to` (final position). Returns a new array. */
export function moveItem<T>(arr: readonly T[], from: number, to: number): T[] {
  const out = arr.slice();
  if (from < 0 || from >= out.length) return out;
  const [x] = out.splice(from, 1);
  out.splice(Math.max(0, Math.min(to, out.length)), 0, x);
  return out;
}

/**
 * Insertion index (0..n) for a pointer at `y`, given the vertical midpoints of the rows.
 * The item is inserted before the first row whose midpoint is below the pointer.
 */
export function insertionIndex(midpoints: readonly number[], y: number): number {
  const i = midpoints.findIndex((m) => y < m);
  return i === -1 ? midpoints.length : i;
}

/** Final index for an item dragged from `from` and dropped at insertion slot `slot`. */
export function slotToIndex(from: number, slot: number): number {
  return slot > from ? slot - 1 : slot;
}

/**
 * Reorder `all` when only `visible` (a subsequence of `all`) can be dragged: visible items are
 * permuted among the slots they occupy, hidden items (e.g. hidden completed rows) keep their place.
 */
export function moveAmongVisible<K>(all: readonly K[], visible: readonly K[], from: number, to: number): K[] {
  const moved = moveItem(visible, from, to);
  const visibleSet = new Set(visible);
  let k = 0;
  return all.map((x) => (visibleSet.has(x) ? moved[k++] : x));
}

/** Task ids in display order, first appearance wins (a delayed and a current occurrence share a task). */
export function taskOrder(items: readonly Occurrence[]): number[] {
  const seen = new Set<number>();
  const out: number[] = [];
  for (const o of items) {
    if (!seen.has(o.taskId)) { seen.add(o.taskId); out.push(o.taskId); }
  }
  return out;
}
