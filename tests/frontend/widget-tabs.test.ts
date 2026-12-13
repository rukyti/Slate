import { describe, it, expect } from "vitest";
import { dayLine, sectionPercent } from "../../src/features/widget/tabs";
import { shouldApplySize, windowSizeFor } from "../../src/features/widget/size";
import { bitmapPath, PIXEL_ICONS } from "../../src/components/pixelIcons";

describe("widget tabs helpers", () => {
  it("sectionPercent rounds and handles empty sections", () => {
    expect(sectionPercent({ completed: 1, total: 3 })).toBe(33);
    expect(sectionPercent({ completed: 0, total: 0 })).toBe(0);
    expect(sectionPercent(undefined)).toBe(0);
  });

  it("dayLine follows the date format setting", () => {
    const d = new Date(2026, 11, 12);
    const weekday = d.toLocaleDateString(undefined, { weekday: "long" });
    const month = d.toLocaleDateString(undefined, { month: "short" });
    expect(dayLine(d, "dmy")).toBe(`${weekday} 12 ${month}`);
    expect(dayLine(d, "mdy")).toBe(`${weekday}, ${month} 12`);
    expect(dayLine(d, "ymd")).toBe(`${weekday} 2026-12-12`);
    expect(dayLine(d, "system")).toContain(weekday);
  });
});

describe("widget size presets", () => {
  it("medium matches the design (no shadow room: the window is the card)", () => {
    expect(windowSizeFor("medium")).toEqual({ w: 288, h: 356 });
    expect(windowSizeFor("small").w).toBeLessThan(windowSizeFor("medium").w);
    expect(windowSizeFor("large").w).toBeGreaterThan(windowSizeFor("medium").w);
  });

  it("applies only on real changes, and on first load only without remembered dimensions", () => {
    expect(shouldApplySize(null, "medium", true)).toBe(false);
    expect(shouldApplySize(null, "medium", false)).toBe(true);
    expect(shouldApplySize("medium", "medium", true)).toBe(false);
    expect(shouldApplySize("medium", "large", true)).toBe(true);
  });
});

describe("pixel icons", () => {
  it("merges horizontal runs into rectangles", () => {
    expect(bitmapPath(["##.#"])).toBe("M0 0h2v1h-2zM3 0h1v1h-1z");
  });

  it("matches the design's bitmaps", () => {
    expect(PIXEL_ICONS.plus.d).toBe("M3 1h1v1h-1zM3 2h1v1h-1zM1 3h5v1h-5zM3 4h1v1h-1zM3 5h1v1h-1z");
    expect(PIXEL_ICONS.check).toMatchObject({ w: 7, h: 7 });
    expect(PIXEL_ICONS.resize).toMatchObject({ w: 6, h: 5 });
  });
});
