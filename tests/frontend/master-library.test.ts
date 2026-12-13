import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import { buildLibraryQuery, defaultSort, emptyFilters, groupByDay, historyNote, historyRangeFrom, nextSort, pageLabel } from "../../src/features/history/library";
import { scheduleSummary } from "../../src/features/history/labels";
import type { ScheduleSpec } from "../../src/types";

vi.mock("../../src/services/api", async () => {
  const f = await import("./master-fixtures");
  return { api: f.makeApiMock(), onChange: vi.fn(async () => () => {}), ApiError: class extends Error {}, NAVIGATE_EVENT: "slate://navigate", CHANGE_EVENT: "slate://changed" };
});

import { api } from "../../src/services/api";
import Library from "../../src/features/history/Library.svelte";
import { makeApiMock, occ } from "./master-fixtures";

const m = api as unknown as ReturnType<typeof makeApiMock>;

describe("buildLibraryQuery", () => {
  it("maps filters, sort and paging", () => {
    const f = { ...emptyFilters("  gym "), categoryId: 3, frequency: "weekly" as const, priority: "high" as const, scheduledFrom: "2026-01-01", completedTo: "2026-12-31" };
    expect(buildLibraryQuery("missed", f, { key: "deadline", descending: false }, 2)).toEqual({
      text: "gym", categoryId: 3, frequency: "weekly", status: "missed", priority: "high",
      scheduledFrom: "2026-01-01", scheduledTo: null, completedFrom: null, completedTo: "2026-12-31",
      taskId: null, sort: "deadline", descending: false, page: 2, pageSize: 50,
    });
    expect(buildLibraryQuery(null, emptyFilters(), defaultSort(null), 0).text).toBeNull();
    expect(defaultSort("completed")).toEqual({ key: "completed", descending: true });
  });

  it("toggles sort direction and labels pages", () => {
    expect(nextSort({ key: "scheduled", descending: true }, "scheduled")).toEqual({ key: "scheduled", descending: false });
    expect(nextSort({ key: "scheduled", descending: true }, "alphabetical")).toEqual({ key: "alphabetical", descending: false });
    expect(nextSort({ key: "alphabetical", descending: false }, "delays")).toEqual({ key: "delays", descending: true });
    expect(pageLabel(0, 50, 312)).toBe("Showing 1–50 of 312");
    expect(pageLabel(6, 50, 312)).toBe("Showing 301–312 of 312");
    expect(pageLabel(0, 50, 0)).toBe("No records");
  });
});

describe("history helpers", () => {
  it("computes range starts, day groups and notes", () => {
    expect(historyRangeFrom("7d", "2026-12-12")).toBe("2026-12-06");
    expect(historyRangeFrom("30d", "2026-03-01")).toBe("2026-01-31");
    expect(historyRangeFrom("all", "2026-12-12")).toBe("");
    const groups = groupByDay([
      occ(1, { scheduledDate: "2026-12-12" }), occ(2, { scheduledDate: "2026-12-12", state: "missed" }), occ(3, { scheduledDate: "2026-12-11" }),
    ]);
    expect(groups.map((g) => [g.date, g.items.length, g.done])).toEqual([["2026-12-12", 2, 1], ["2026-12-11", 1, 1]]);
    expect(historyNote(occ(1, { state: "skipped", skipReason: "Rest day" }))).toBe("“Rest day”");
    expect(historyNote(occ(1, { delayCount: 2, completedLate: true }))).toBe("Delayed 2× · Completed late");
    expect(historyNote(occ(1))).toBe("");
  });
});

describe("schedule summaries", () => {
  const base: ScheduleSpec = { frequency: "daily", recurring: true, weekdays: 0, monthDay: null, lastDayOfMonth: false, startDate: null, dueDate: null, dueTime: null, reminderTime: null };
  it("describes common schedules", () => {
    expect(scheduleSummary({ ...base, weekdays: 0b0100101 })).toBe("Mon, Wed, Sat");
    expect(scheduleSummary(base)).toBe("Every day");
    expect(scheduleSummary({ ...base, frequency: "weekly", weekdays: 0b0010000 })).toBe("Weekly, due Fri");
    expect(scheduleSummary({ ...base, frequency: "monthly", monthDay: 31 })).toBe("Every month on the 31st (last day in shorter months)");
    expect(scheduleSummary({ ...base, frequency: "monthly", monthDay: 2 })).toBe("Every month on the 2nd");
    expect(scheduleSummary({ ...base, frequency: "monthly", lastDayOfMonth: true, dueTime: "18:00" })).toBe("Every month on the last day, by 18:00");
  });
});

describe("Library view", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    m.queryLibrary.mockImplementation(async (q: { page: number; pageSize: number }) => ({ items: [occ(1), occ(2)], total: 312, page: q.page, pageSize: q.pageSize }));
  });
  afterEach(() => cleanup());

  it("queries the status, sorts from the filters and paginates", async () => {
    render(Library, { props: { status: "completed", title: "Completed" } });
    await screen.findByText("Showing 1–50 of 312");
    expect(m.queryLibrary).toHaveBeenLastCalledWith(expect.objectContaining({ status: "completed", sort: "completed", descending: true, page: 0, pageSize: 50 }));
    // No table header any more; sorting sits behind "Filters".
    expect(screen.queryByRole("columnheader")).toBeNull();
    expect(screen.queryByLabelText("Sort")).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: /^Filters/ }));
    await fireEvent.change(screen.getByLabelText("Sort"), { target: { value: "deadline" } });
    await waitFor(() => expect(m.queryLibrary).toHaveBeenLastCalledWith(expect.objectContaining({ sort: "deadline", descending: true, page: 0 })));
    await fireEvent.click(screen.getByRole("button", { name: /switch to ascending/ }));
    await waitFor(() => expect(m.queryLibrary).toHaveBeenLastCalledWith(expect.objectContaining({ sort: "deadline", descending: false })));

    await fireEvent.click(screen.getByRole("button", { name: /Next/ }));
    await waitFor(() => expect(m.queryLibrary).toHaveBeenLastCalledWith(expect.objectContaining({ page: 1 })));
    await screen.findByText("Showing 51–100 of 312");
  });

  it("applies filters and resets to the first page", async () => {
    render(Library, { props: { status: "missed", title: "Missed" } });
    await screen.findByText("Showing 1–50 of 312");
    // Newest first: the next page holds older records.
    await fireEvent.click(screen.getByRole("button", { name: /Older/ }));
    await waitFor(() => expect(m.queryLibrary).toHaveBeenLastCalledWith(expect.objectContaining({ page: 1 })));
    await fireEvent.click(screen.getByRole("button", { name: /^Filters/ }));
    await fireEvent.change(screen.getByLabelText("Priority"), { target: { value: "urgent" } });
    await fireEvent.change(screen.getByLabelText("Scheduled from"), { target: { value: "2026-11-01" } });
    await waitFor(() => expect(m.queryLibrary).toHaveBeenLastCalledWith(expect.objectContaining({
      status: "missed", priority: "urgent", scheduledFrom: "2026-11-01", page: 0,
    })));
  });

  it("corrects a record through the row menu", async () => {
    render(Library, { props: { status: "completed", title: "Completed" } });
    await screen.findByText("Task 1");
    await fireEvent.click(screen.getByRole("button", { name: "Correct record for Task 1" }));
    await fireEvent.click(screen.getByRole("menuitem", { name: "Mark missed" }));
    await waitFor(() => expect(m.correctOccurrence).toHaveBeenCalledWith(1, "missed"));
  });

  it("shows status chips with counts and switches status", async () => {
    const totals: Record<string, number> = { all: 34, completed: 17, missed: 8, skipped: 5, delayed: 2 };
    m.queryLibrary.mockImplementation(async (q: { page: number; pageSize: number; status?: string | null }) =>
      q.pageSize === 1 ? { items: [], total: totals[q.status ?? "all"], page: 0, pageSize: 1 } : { items: [occ(1), occ(2)], total: 34, page: q.page, pageSize: q.pageSize });
    const onstatus = vi.fn();
    render(Library, { props: { status: null, title: "History", chips: true, onstatus } });
    const chips = screen.getByRole("radiogroup", { name: "Status" });
    expect(await within(chips).findByRole("radio", { name: "Completed 17" })).toBeTruthy();
    expect(within(chips).getByRole("radio", { name: "All 34" }).getAttribute("aria-checked")).toBe("true");
    expect(within(chips).getByRole("radio", { name: "Missed 8" })).toBeTruthy();
    expect(within(chips).getByRole("radio", { name: "Skipped 5" })).toBeTruthy();
    expect(within(chips).getByRole("radio", { name: "Delayed 2" })).toBeTruthy();
    // Counts use the same filters as the table (7-day range by default).
    expect(m.queryLibrary).toHaveBeenCalledWith(expect.objectContaining({ status: "missed", pageSize: 1, scheduledFrom: expect.any(String) }));
    await fireEvent.click(within(chips).getByRole("radio", { name: "Skipped 5" }));
    expect(onstatus).toHaveBeenCalledWith("skipped");
    // Records are grouped by day with a done count.
    expect(await screen.findByText("2 of 2 done")).toBeTruthy();
  });

  it("filters by range key and period behind the Filters button", async () => {
    render(Library, { props: { status: null, title: "History", chips: true } });
    await screen.findByText("Showing 1–50 of 312");
    expect(screen.getByText("312 entries in the last 7 days")).toBeTruthy();
    const last = () => m.queryLibrary.mock.calls.filter((c) => (c[0] as { pageSize: number }).pageSize === 50).at(-1)![0] as Record<string, unknown>;
    expect(last().scheduledFrom).not.toBeNull();
    expect(screen.queryByRole("button", { name: "All time" })).toBeNull();
    const toggle = screen.getByRole("button", { name: /^Filters/ });
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    await fireEvent.click(toggle);
    await fireEvent.click(screen.getByRole("button", { name: "All time" }));
    await waitFor(() => expect(last().scheduledFrom).toBeNull());
    expect(screen.getByRole("button", { name: "All time" }).getAttribute("aria-pressed")).toBe("true");
    expect(await screen.findByText("312 entries in total")).toBeTruthy();
    expect(screen.getByRole("button", { name: /^Filters \(1\)/ })).toBeTruthy();
    await fireEvent.change(screen.getByLabelText("Period"), { target: { value: "weekly" } });
    await waitFor(() => expect(last()).toEqual(expect.objectContaining({ frequency: "weekly", page: 0 })));
  });

  it("shows status, note and time on each row, grouped by day", async () => {
    const today = new Date();
    const p = (n: number) => String(n).padStart(2, "0");
    const d = `${today.getFullYear()}-${p(today.getMonth() + 1)}-${p(today.getDate())}`;
    m.queryLibrary.mockImplementation(async (q: { page: number; pageSize: number }) => ({
      items: [
        occ(1, { scheduledDate: d, title: "Clean bedroom", state: "pending", outcome: "pending", completedUtc: null, frequency: "weekly", periodEnd: "2026-12-13" }),
        occ(2, { scheduledDate: d, title: "Take vitamins", state: "skipped", outcome: "skipped", completedUtc: null, skipReason: "Ran out" }),
        occ(3, { scheduledDate: d, title: "Go to the gym", state: "missed", outcome: "missed", completedUtc: null }),
      ],
      total: 3, page: q.page, pageSize: q.pageSize,
    }));
    render(Library, { props: { status: null, title: "History", chips: true } });
    const head = await screen.findByRole("heading", { level: 2, name: /^Today, / });
    expect(head.textContent).toContain("0 of 3 done");
    const rows = Array.from(document.querySelectorAll(".hist-row"));
    expect(rows.map((r) => r.querySelector(".hist-status")?.textContent?.trim())).toEqual(["Open", "Skipped", "Missed"]);
    expect(rows[0].querySelector(".hist-note")?.textContent).toBe("weekly");
    expect(rows[0].querySelector(".hist-time")?.textContent).toBe(new Date(2026, 11, 13).toLocaleDateString(undefined, { weekday: "short" }));
    expect(rows[1].querySelector(".hist-note")?.textContent).toBe("“Ran out”");
    expect(rows[1].querySelector(".hist-time")?.textContent).toBe("–");
    expect(rows[2].querySelector(".pill-missed")).not.toBeNull();
    expect(screen.queryByRole("table")).toBeNull();
  });
});
