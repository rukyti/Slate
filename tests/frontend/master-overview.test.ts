import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import { makeApiMock, statsFixture } from "./master-fixtures";

vi.mock("../../src/services/api", async () => {
  const f = await import("./master-fixtures");
  return { api: f.makeApiMock(), onChange: vi.fn(async () => () => {}), ApiError: class extends Error {}, NAVIGATE_EVENT: "slate://navigate", CHANGE_EVENT: "slate://changed" };
});

import { api } from "../../src/services/api";
import Overview from "../../src/features/dashboard/Overview.svelte";
import { nav } from "../../src/features/dashboard/nav.svelte";
import { alsoLine, chartBuckets, describeEvent, rangeCaption, rangeForKey } from "../../src/features/dashboard/overview";
import { day } from "./master-fixtures";

const m = api as unknown as ReturnType<typeof makeApiMock>;
const tile = (label: string) => screen.getAllByText(label).map((el) => el.closest(".stat")).find(Boolean) as HTMLElement;

describe("Overview", () => {
  beforeEach(() => { vi.clearAllMocks(); nav.go("overview"); });
  afterEach(() => cleanup());

  it("renders four stats, the summary line, the pixel range and the charts", async () => {
    m.overviewStats.mockResolvedValue(statsFixture());
    render(Overview);
    await screen.findByText("Current streak");
    expect(m.overviewStats).toHaveBeenCalledWith({ preset: "last7_days", from: null, to: null });
    expect(screen.getByText("6–12 DEC 2026")).toBeTruthy();
    const labels = Array.from(document.querySelectorAll(".stat-label")).map((e) => e.textContent);
    expect(labels).toEqual(["Completion", "Completed", "Missed", "Current streak"]);
    const rateTile = tile("Completion");
    expect(rateTile.classList.contains("provisional")).toBe(true);
    expect(rateTile.querySelector(".stat-value")?.textContent).toBe("70%so far");
    expect(rateTile.getAttribute("title")).toContain("completed ÷ eligible scheduled occurrences × 100");
    expect(tile("Completed").querySelector(".stat-value")?.textContent).toBe("14");
    expect(tile("Missed").querySelector(".stat-value")?.textContent).toBe("3");
    const streak = tile("Current streak");
    expect(streak.querySelector(".stat-value")?.textContent).toBe("3days");
    expect(streak.getAttribute("title")).toContain("Days with nothing scheduled are neutral");
    expect(streak.getAttribute("title")).toContain("Best: 9 days");
    expect(screen.getByText(/Also 1 skipped, 2 delayed and 2 still open\. 1 overdue now\./)).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Daily completion" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Last 12 months" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "This month" })).toBeTruthy();
    // The busier panels are gone.
    expect(screen.queryByRole("heading", { name: "By period" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "Recent activity" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "By category" })).toBeNull();
    expect(m.queryLibrary).not.toHaveBeenCalled();
  });

  it("omits the provisional marker for closed ranges", async () => {
    m.overviewStats.mockResolvedValue(statsFixture({ provisional: false }));
    render(Overview);
    await screen.findByText("Current streak");
    await waitFor(() => expect(screen.queryAllByText("so far").length).toBe(0));
  });

  it("switches range with the segmented keys and the other-range menu", async () => {
    m.overviewStats.mockResolvedValue(statsFixture());
    render(Overview);
    await screen.findByText("Current streak");
    const keys = within(screen.getByRole("group", { name: "Date range" })).getAllByRole("button").map((b) => b.textContent);
    expect(keys).toEqual(["7 days", "30 days", "Year"]);
    await fireEvent.click(screen.getByRole("button", { name: "30 days" }));
    await waitFor(() => expect(m.overviewStats).toHaveBeenLastCalledWith({ preset: "last30_days", from: null, to: null }));
    expect(screen.getByRole("button", { name: "30 days" }).getAttribute("aria-pressed")).toBe("true");
    await fireEvent.click(screen.getByRole("button", { name: "Year" }));
    await waitFor(() => expect(m.overviewStats).toHaveBeenLastCalledWith({ preset: "current_year", from: null, to: null }));
    await fireEvent.change(screen.getByLabelText("Other range"), { target: { value: "90d" } });
    await waitFor(() => expect(m.overviewStats).toHaveBeenLastCalledWith(expect.objectContaining({ preset: "custom" })));
    await fireEvent.change(screen.getByLabelText("Other range"), { target: { value: "current_month" } });
    await waitFor(() => expect(m.overviewStats).toHaveBeenLastCalledWith({ preset: "current_month", from: null, to: null }));
    expect(screen.getByRole("button", { name: "Year" }).getAttribute("aria-pressed")).toBe("false");
  });

  it("opens the calendar from the month grid", async () => {
    m.overviewStats.mockResolvedValue(statsFixture());
    render(Overview);
    const grid = await screen.findByRole("grid");
    const cell = within(grid).getAllByRole("gridcell").find((c) => c.tagName === "BUTTON")!;
    await fireEvent.click(cell);
    expect(nav.view).toBe("calendar");
    expect(nav.date).toMatch(/^\d{4}-\d{2}-\d{2}$/);
  });
});

describe("overview helpers", () => {
  it("describes delays with the target time", () => {
    const now = new Date(2026, 11, 12, 10, 0);
    const to = new Date(2026, 11, 15, 9, 0);
    const ev = { id: 1, taskId: 1, occurrenceId: 1, kind: "delayed" as const, atUtc: now.toISOString(), title: "Pay rent", payload: { to: to.toISOString() } };
    expect(describeEvent(ev, now)).toMatch(/^Delayed ‘Pay rent’ to \w+ /);
    expect(describeEvent({ id: 2, taskId: 1, occurrenceId: 1, kind: "skipped", atUtc: now.toISOString(), title: "Run", payload: { reason: "Rain" } }, now)).toBe("Skipped ‘Run’: Rain");
  });

  it("builds range captions, summary lines, ranges and buckets", () => {
    expect(rangeCaption("2026-12-06", "2026-12-12")).toBe("6–12 DEC 2026");
    expect(rangeCaption("2026-11-28", "2026-12-04")).toBe("28 NOV – 4 DEC 2026");
    expect(rangeCaption("2025-12-30", "2026-01-05")).toBe("30 DEC 2025 – 5 JAN 2026");
    expect(rangeCaption("2026-12-12", "2026-12-12")).toBe("12 DEC 2026");
    expect(alsoLine({ skipped: 5, delayed: 2, pending: 4 })).toBe("Also 5 skipped, 2 delayed and 4 still open.");
    expect(rangeForKey("90d", "2026-12-12")).toEqual({ preset: "custom", from: "2026-09-14", to: "2026-12-12" });
    const days = Array.from({ length: 60 }, (_, i) => day(`2026-${i < 30 ? "11" : "12"}-${String((i % 30) + 1).padStart(2, "0")}`, { scheduled: 1, completed: 1 }));
    const weekly = chartBuckets(days, "2026-12-12");
    expect(weekly.unit).toBe("week");
    expect(weekly.buckets.length).toBe(9);
    expect(weekly.buckets[0].completed).toBe(7);
    expect(chartBuckets(days.slice(0, 7), "2026-11-03").buckets.find((b) => b.current)?.key).toBe("2026-11-03");
  });
});
