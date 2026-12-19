import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import { block, makeApiMock, occ, statsFixture } from "./master-fixtures";

vi.mock("../../src/services/api", async () => {
  const f = await import("./master-fixtures");
  return { api: f.makeApiMock(), onChange: vi.fn(async () => () => {}), ApiError: class extends Error {}, NAVIGATE_EVENT: "slate://navigate", CHANGE_EVENT: "slate://changed" };
});

import { api } from "../../src/services/api";
import Overview from "../../src/features/dashboard/Overview.svelte";
import { nav } from "../../src/features/dashboard/nav.svelte";
import { alsoLine, chartBuckets, describeEvent, rangeCaption, rangeForKey, upcomingDays } from "../../src/features/dashboard/overview";
import type { WidgetView } from "../../src/types";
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

const open = (id: number, due: string, o = {}) =>
  occ(id, { title: `Task ${id}`, state: "pending", outcome: "pending", completedUtc: null, effectiveDeadlineUtc: due, hasDueTime: true, periodEnd: "2026-12-01", ...o });
const viewOf = (items: ReturnType<typeof occ>[], overdue: ReturnType<typeof occ>[] = []): WidgetView => ({
  productivityDate: "2026-12-10", generatedUtc: "2026-12-10T09:00:00Z", commitmentsToday: [],
  sections: [{ section: "daily", items, overdue, completed: 0, total: items.length, periodStart: "2026-12-10", periodEnd: "2026-12-10" }],
});

describe("upcomingDays", () => {
  it("places open tasks on their due day, overdue on today, and counts the rest as later", () => {
    const view = viewOf(
      [open(1, "2026-12-10T12:00:00Z"), open(2, "2026-12-11T12:00:00Z"), open(3, "2026-12-30T12:00:00Z"), open(4, "2026-12-10T12:00:00Z", { state: "completed" })],
      [open(5, "2026-12-08T12:00:00Z", { isOverdue: true })],
    );
    const { days, later } = upcomingDays(view, [block("2026-12-12", 5, "09:00", "17:00", "Work")], "2026-12-10");
    expect(days.map((d) => d.label).slice(0, 2)).toEqual(["Today", "Tomorrow"]);
    expect(days).toHaveLength(7);
    expect(days[0].tasks.map((t) => t.id)).toEqual([5, 1]);
    expect(days[1].tasks.map((t) => t.id)).toEqual([2]);
    expect(days[2].blocks.map((b) => b.label)).toEqual(["Work"]);
    expect(later).toBe(1);
  });

  it("puts a task without a due time on the day before its reset deadline", () => {
    const daily = open(1, "2026-12-11T04:00:00", { hasDueTime: false, periodEnd: "2026-12-11" });
    const delayed = open(2, "2026-12-12T04:00:00", { hasDueTime: false, periodEnd: "2026-12-11", state: "delayed" });
    const weekly = open(3, "2026-12-14T04:00:00", { hasDueTime: false, periodEnd: "2026-12-14" });
    const { days } = upcomingDays(viewOf([daily, delayed, weekly]), [], "2026-12-10");
    expect(days[0].tasks.map((t) => t.id)).toEqual([1]);
    expect(days[1].tasks.map((t) => t.id)).toEqual([2]);
    expect(days[3].tasks.map((t) => t.id)).toEqual([3]);
  });
});

describe("Overview coming up", () => {
  beforeEach(() => { vi.clearAllMocks(); nav.go("overview"); });
  afterEach(() => cleanup());

  it("shows the next days and opens a day in the calendar", async () => {
    m.overviewStats.mockResolvedValue(statsFixture());
    m.widgetView.mockResolvedValue(viewOf([open(1, "2026-12-11T12:00:00Z", { title: "Revise notes" })]));
    render(Overview);
    expect(await screen.findByText("Revise notes")).toBeTruthy();
    expect(m.commitmentsBetween).toHaveBeenCalledWith("2026-12-10", "2026-12-16");
    await fireEvent.click(screen.getByRole("button", { name: /Tomorrow/ }));
    expect(nav.date).toBe("2026-12-11");
  });

  it("uses the backend productivity date for the 90 day range", async () => {
    m.overviewStats.mockResolvedValue(statsFixture());
    render(Overview);
    await screen.findByText("Current streak");
    await fireEvent.change(document.querySelector("#ov-other") as HTMLSelectElement, { target: { value: "90d" } });
    await waitFor(() => expect(m.overviewStats).toHaveBeenLastCalledWith({ preset: "custom", from: "2026-09-12", to: "2026-12-10" }));
  });

  it("explains an empty daily completion chart", async () => {
    m.overviewStats.mockResolvedValue(statsFixture({ daily: [] }));
    render(Overview);
    expect(await screen.findByText(/Nothing was scheduled in this range yet/)).toBeTruthy();
  });
});
