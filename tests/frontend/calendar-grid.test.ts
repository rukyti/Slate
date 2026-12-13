import { describe, it, expect, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/svelte";
import { buildMonthGrid, addMonths } from "../../src/features/calendar/grid";

vi.mock("../../src/services/api", async () => {
  const f = await import("./master-fixtures");
  return { api: f.makeApiMock(), onChange: vi.fn(async () => () => {}), ApiError: class extends Error {}, NAVIGATE_EVENT: "slate://navigate", CHANGE_EVENT: "slate://changed" };
});

import { api } from "../../src/services/api";
import { settings } from "../../src/stores/settings.svelte";
import { nav } from "../../src/features/dashboard/nav.svelte";
import CalendarView from "../../src/features/calendar/CalendarView.svelte";
import { settingsFixture, makeApiMock, day } from "./master-fixtures";

const m = api as unknown as ReturnType<typeof makeApiMock>;

describe("month grid", () => {
  it("lays out February 2028 (leap year) with a Sunday week start", () => {
    const weeks = buildMonthGrid(2028, 2, 6);
    expect(weeks.length).toBe(5);
    expect(weeks[0][0]).toEqual({ date: "2028-01-30", day: 30, inMonth: false });
    expect(weeks[0][2]).toEqual({ date: "2028-02-01", day: 1, inMonth: true }); // Tuesday
    const flat = weeks.flat();
    expect(flat.filter((c) => c.inMonth).length).toBe(29);
    expect(flat.find((c) => c.date === "2028-02-29")?.inMonth).toBe(true);
    expect(weeks[4][6]).toEqual({ date: "2028-03-04", day: 4, inMonth: false }); // Saturday
  });

  it("lays out February 2028 with a Monday week start", () => {
    const weeks = buildMonthGrid(2028, 2, 0);
    expect(weeks[0][0].date).toBe("2028-01-31");
    expect(weeks[0][1].date).toBe("2028-02-01");
  });

  it("navigates months across years", () => {
    expect(addMonths(2028, 1, -1)).toEqual({ year: 2027, month: 12 });
    expect(addMonths(2028, 12, 1)).toEqual({ year: 2029, month: 1 });
    expect(addMonths(2028, 2, 12)).toEqual({ year: 2029, month: 2 });
  });
});

describe("CalendarView", () => {
  it("renders Feb 2028 with Sunday first and loads the selected day", async () => {
    const s = settingsFixture();
    s.general.weekStart = 6;
    settings.value = s;
    m.calendarMonth.mockImplementation(async (year: number, month: number) => ({
      year, month, today: "2028-02-10", days: [day("2028-02-03", { scheduled: 2, completed: 1, missed: 1, rate: 50 })],
    }));
    nav.date = "2028-02-14";
    const { container } = render(CalendarView);
    await screen.findByText(/February 2028/);
    expect(m.calendarMonth).toHaveBeenCalledWith(2028, 2);
    const heads = Array.from(container.querySelectorAll(".cal-head")).map((h) => h.textContent);
    expect(heads[0]).toBe(new Date(2028, 1, 6).toLocaleDateString(undefined, { weekday: "short" })); // a Sunday
    expect(container.querySelectorAll(".cal-cell").length).toBe(35);
    expect(container.querySelector('[data-date="2028-02-14"]')?.getAttribute("aria-selected")).toBe("true");
    expect(m.dayDetail).toHaveBeenCalledWith("2028-02-14");
    await screen.findAllByText(/reset time \(04:00\)/);
    await waitFor(() => expect(container.querySelector('[data-date="2028-02-03"] .cal-missed')).toBeTruthy());
  });
});
