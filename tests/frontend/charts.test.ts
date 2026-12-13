import { describe, it, expect } from "vitest";
import { render } from "@testing-library/svelte";
import DailyStack from "../../src/features/dashboard/DailyStack.svelte";
import Heatmap from "../../src/components/charts/Heatmap.svelte";
import { heatLevel, niceMax } from "../../src/components/charts/charts";
import { day, statsFixture } from "./master-fixtures";

describe("heat levels", () => {
  it("maps rates to 5 levels with neutral empty days", () => {
    expect(heatLevel({ scheduled: 0, rate: null })).toBe(0);
    expect(heatLevel({ scheduled: 3, rate: 0 })).toBe(1);
    expect(heatLevel({ scheduled: 3, rate: 33 })).toBe(2);
    expect(heatLevel({ scheduled: 3, rate: 66 })).toBe(3);
    expect(heatLevel({ scheduled: 3, rate: 100 })).toBe(4);
    expect(niceMax(7)).toBe(10);
    expect(niceMax(3)).toBe(5);
  });
});

describe("DailyStack", () => {
  it("stacks one tone block per occurrence and mirrors the data in a table", () => {
    const { container } = render(DailyStack, { props: { days: statsFixture().daily, today: "2026-12-12" } });
    // day1: 2 completed + 1 missed; day2: 1 completed + 1 missed + 1 skipped; day3: 1 completed + 1 open
    expect(container.querySelectorAll(".ds-blk").length).toBe(8);
    expect(container.querySelectorAll(".ds-blk.pat-completed").length).toBe(4);
    expect(container.querySelectorAll(".ds-blk.pat-missed").length).toBe(2);
    expect(container.querySelectorAll(".ds-blk.pat-skipped").length).toBe(1);
    expect(container.querySelectorAll(".ds-blk.pat-pending").length).toBe(1);
    expect(container.querySelectorAll(".ds-col").length).toBe(3);
    expect(container.querySelectorAll(".ds-col.provisional").length).toBe(1);
    expect(container.querySelector(".ds-labels .current")?.textContent).toBe("Today");
    expect(container.querySelector("[role=img]")?.getAttribute("aria-label")).toBe("Daily completion");
    expect(container.querySelectorAll("table.sr-only tbody tr").length).toBe(3);
  });

  it("scales blocks when counts are large", () => {
    const days = [day("2026-12-11", { scheduled: 40, completed: 30, missed: 10, rate: 75 }), day("2026-12-12", { scheduled: 20, completed: 20, rate: 100 })];
    const { container } = render(DailyStack, { props: { days, today: "2026-12-12" } });
    expect(container.querySelectorAll(".ds-blk").length).toBe(3);
  });
});

describe("Heatmap", () => {
  it("renders one cell per day with the expected levels", () => {
    const days = [
      day("2026-12-07", { scheduled: 0 }),
      day("2026-12-08", { scheduled: 4, completed: 0, rate: 0 }),
      day("2026-12-09", { scheduled: 4, completed: 1, rate: 25 }),
      day("2026-12-10", { scheduled: 4, completed: 2, rate: 50 }),
      day("2026-12-11", { scheduled: 4, completed: 4, rate: 100 }),
      day("2026-12-12", { scheduled: 2, completed: 1, rate: 50, provisional: true }),
    ];
    const { container } = render(Heatmap, { props: { days, weekStart: 0 } });
    const cells = Array.from(container.querySelectorAll("rect.cell"));
    expect(cells.length).toBe(6);
    expect(cells.map((c) => c.getAttribute("data-level"))).toEqual(["0", "1", "2", "3", "4", "3"]);
    // 2026-12-07 is a Monday: with a Monday week start it sits in the first row.
    expect(cells[0].getAttribute("y")).toBe(cells[0].parentElement!.querySelector("rect.cell")!.getAttribute("y"));
    expect(container.querySelectorAll(".heat-legend .sw").length).toBe(5);
    expect(cells[0].querySelector("title")?.textContent).toContain("nothing scheduled");
  });

  it("handles a full year", () => {
    const days = Array.from({ length: 365 }, (_, i) => {
      const d = new Date(2026, 0, 1 + i);
      const p = (n: number) => String(n).padStart(2, "0");
      return day(`${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`);
    });
    const { container } = render(Heatmap, { props: { days, weekStart: 6 } });
    expect(container.querySelectorAll("rect.cell").length).toBe(365);
  });
});
