// Sticky widget S / M / L presets. Medium is the design width (288); its height fits the design's
// readout, tabs, five task rows and the add row (the drawn mock-up measures ~354 tall, the
// settings caption says 334). The sticky has no drop shadow, so the window is the card size.
// Small is limited by the window's minimum width (260 logical px, set in Rust).
import type { WidgetSize } from "../../types";

export const SHADOW_PX = 0;

export const WIDGET_SIZES: Record<WidgetSize, { w: number; h: number }> = {
  small: { w: 260, h: 322 },
  medium: { w: 288, h: 356 },
  large: { w: 340, h: 420 },
};

/** Logical window size for a preset. */
export function windowSizeFor(size: WidgetSize): { w: number; h: number } {
  const s = WIDGET_SIZES[size] ?? WIDGET_SIZES.medium;
  return { w: s.w + SHADOW_PX, h: s.h + SHADOW_PX };
}

/**
 * Decides whether a size preset should be applied to the window. `prev` is the preset seen
 * last time (null on first load). On first load the window keeps the user's remembered
 * dimensions when rememberDimensions is on; afterwards only real changes resize it.
 */
export function shouldApplySize(prev: WidgetSize | null, next: WidgetSize, rememberDimensions: boolean): boolean {
  if (prev === null) return !rememberDimensions;
  return prev !== next;
}
