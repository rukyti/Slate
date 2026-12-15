import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";

vi.mock("../../src/services/api", async () => {
  const f = await import("./master-fixtures");
  return { api: f.makeApiMock(), onChange: vi.fn(async () => () => {}), ApiError: class extends Error {}, NAVIGATE_EVENT: "slate://navigate", CHANGE_EVENT: "slate://changed" };
});

import { api } from "../../src/services/api";
import SchedulePage from "../../src/features/schedule/SchedulePage.svelte";
import CalendarView from "../../src/features/calendar/CalendarView.svelte";
import { nav } from "../../src/features/dashboard/nav.svelte";
import { setFormatPrefs } from "../../src/utils/format";
import { block, day, makeApiMock } from "./master-fixtures";
import {
  formatDayPreview, isoMonday, layoutWeek, nextMatchingDate, parseDayInput, relativeDays, sectionForDue, shiftBlocks, toInputs,
  validateBlocks,
} from "../../src/features/schedule/scheduleModel";

const m = api as unknown as ReturnType<typeof makeApiMock>;

beforeEach(() => {
  vi.clearAllMocks();
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 11, 12, 12, 0));
  setFormatPrefs({ time: "h24", date: "dmy" });
  nav.closeTask();
  nav.date = null;
});
afterEach(() => { cleanup(); vi.useRealTimers(); });

async function setup() {
  const user = userEvent.setup();
  render(SchedulePage);
  await screen.findByText("Using default template ‘Work weeks’");
  return user;
}

describe("SchedulePage", () => {
  it("renders the week, its blocks, the source label, deadlines and long-range tasks", async () => {
    await setup();
    expect(m.weekAgenda).toHaveBeenCalledWith("2026-12-07");
    expect(screen.getByText("Week of 7 Dec")).toBeTruthy();
    expect(screen.getAllByText("Work")).toHaveLength(2);
    expect(screen.getByText("Night shift")).toBeTruthy();
    expect(screen.getByText("22:00–02:00 →")).toBeTruthy();
    const due = screen.getByRole("button", { name: /Submit report/ });
    expect(due.classList.contains("conflict")).toBe(true);
    expect(due.getAttribute("title")).toBe("Due 08:00 Fri falls during Work (07:00–15:00)");
    expect(screen.getByText("Uni assignment")).toBeTruthy();
    expect(screen.getByText(/Due Fri 1 Jan 2027 · in 20 days/)).toBeTruthy();
    // Clicking a deadline opens the task detail panel.
    await fireEvent.click(due);
    expect(nav.taskId).toBe(31);
  });

  it("navigates weeks", async () => {
    const user = await setup();
    await user.click(screen.getByRole("button", { name: "Next week" }));
    await waitFor(() => expect(m.weekAgenda).toHaveBeenLastCalledWith("2026-12-14"));
    expect(screen.getByText("Week of 14 Dec")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "This week" }));
    await waitFor(() => expect(m.weekAgenda).toHaveBeenLastCalledWith("2026-12-07"));
  });

  it("applies a template to N weeks", async () => {
    const user = await setup();
    await user.click(screen.getByRole("button", { name: "Apply template…" }));
    const dlg = screen.getByRole("dialog", { name: "Apply template" });
    await user.selectOptions(within(dlg).getByRole("combobox", { name: "Template" }), "2");
    await user.selectOptions(within(dlg).getByRole("combobox", { name: "Number of weeks" }), "4");
    await user.click(within(dlg).getByRole("button", { name: "Apply" }));
    expect(m.applyTemplateToWeeks).toHaveBeenCalledWith("2026-12-07", 4, 2);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("block editor: rejects end == start, allows overnight with a hint, adds shifts", async () => {
    const user = await setup();
    await user.click(screen.getByRole("button", { name: /Edit week/ }));
    const dlg = screen.getByRole("dialog");
    expect(within(dlg).getByText("Ends the next day (overnight).")).toBeTruthy();
    const ends = within(dlg).getAllByLabelText("End");
    await fireEvent.input(ends[0], { target: { value: "07:00" } });
    await user.click(within(dlg).getByRole("button", { name: "Save week" }));
    expect(within(dlg).getByText("End time must differ from the start time.")).toBeTruthy();
    expect(m.setWeekBlocks).not.toHaveBeenCalled();

    await fireEvent.input(ends[0], { target: { value: "15:00" } });
    // Quick "Add event": Monday + Tuesday gym, in pink.
    await user.click(within(dlg).getByRole("checkbox", { name: "Monday" }));
    await user.click(within(dlg).getByRole("checkbox", { name: "Tuesday" }));
    await fireEvent.input(within(dlg).getByLabelText("Event start"), { target: { value: "18:00" } });
    await fireEvent.input(within(dlg).getByLabelText("Event end"), { target: { value: "19:00" } });
    const label = within(dlg).getByLabelText("Event label");
    await user.clear(label);
    await user.type(label, "Gym");
    await user.click(within(dlg).getByRole("radio", { name: "Pink" }));
    await user.click(within(dlg).getByRole("button", { name: "Add event" }));
    await user.click(within(dlg).getByRole("button", { name: "Save week" }));
    expect(m.setWeekBlocks).toHaveBeenCalledWith("2026-12-07", [
      { weekday: 0, start: "18:00", end: "19:00", label: "Gym", color: "pink" },
      { weekday: 1, start: "18:00", end: "19:00", label: "Gym", color: "pink" },
      { weekday: 4, start: "07:00", end: "15:00", label: "Work", color: "slate" },
      { weekday: 5, start: "07:00", end: "15:00", label: "Work", color: "slate" },
      { weekday: 6, start: "22:00", end: "02:00", label: "Night shift", color: "slate" },
    ]);
  });

  it("manages templates: create, set default, delete", async () => {
    const user = await setup();
    await user.click(screen.getByRole("radio", { name: "Use Uni weeks as default" }));
    expect(m.saveTemplate).toHaveBeenCalledWith(2, "Uni weeks", [{ weekday: 0, start: "09:00", end: "12:00", label: "Lectures", color: "slate" }], true);

    await user.click(screen.getByRole("button", { name: /New template/ }));
    let dlg = screen.getByRole("dialog", { name: "New template" });
    await user.type(within(dlg).getByRole("textbox", { name: "Name" }), "Exam weeks");
    await user.click(within(dlg).getByRole("button", { name: "Add row" }));
    await user.clear(within(dlg).getByLabelText("Label"));
    await user.type(within(dlg).getByLabelText("Label"), "Exam");
    await user.click(within(dlg).getByRole("button", { name: "Save template" }));
    expect(m.saveTemplate).toHaveBeenLastCalledWith(null, "Exam weeks", [{ weekday: 0, start: "09:00", end: "17:00", label: "Exam", color: "slate" }], false);

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const rows = screen.getAllByRole("button", { name: "Delete" });
    await user.click(rows[1]);
    dlg = screen.getByRole("alertdialog", { name: "Delete template?" });
    await user.click(within(dlg).getByRole("button", { name: "Delete" }));
    expect(m.deleteTemplate).toHaveBeenCalledWith(2);
  });

  it("saves the week as a template and resets a customised week", async () => {
    m.weekAgenda.mockImplementation(async () => {
      const f = await import("./master-fixtures");
      return f.agendaFixture({ schedule: f.weekFixture({ source: "custom", templateId: null, templateName: null }) });
    });
    const user = userEvent.setup();
    render(SchedulePage);
    await screen.findByText("Custom week");
    await user.click(screen.getByRole("button", { name: "Save as template…" }));
    await user.type(screen.getByRole("textbox", { name: "Template name" }), "My weeks");
    await user.click(screen.getByRole("button", { name: "Save template" }));
    expect(m.saveWeekAsTemplate).toHaveBeenCalledWith("2026-12-07", "My weeks");
    await user.click(screen.getByRole("button", { name: "Reset to default" }));
    expect(m.resetWeek).toHaveBeenCalledWith("2026-12-07");
  });
});

describe("SchedulePage one-off events", () => {
  beforeEach(async () => {
    const f = await import("./master-fixtures");
    m.weekAgenda.mockImplementation(async () => f.agendaFixture());
  });

  it("adds an event on a typed date without customising the week", async () => {
    const user = await setup();
    await user.click(screen.getByRole("button", { name: /Edit week/ }));
    const dlg = screen.getByRole("dialog");
    await user.click(within(dlg).getByRole("radio", { name: "On a date" }));
    const date = within(dlg).getByLabelText("Event date");
    await user.type(date, "32nd");
    expect(within(dlg).getByText("Couldn't read that date.")).toBeTruthy();
    await user.clear(date);
    // Today is Sat 12 Dec 2026.
    await user.type(date, "16th");
    expect(within(dlg).getByText("Wed 16 Dec 2026")).toBeTruthy();
    await fireEvent.input(within(dlg).getByLabelText("Event start"), { target: { value: "09:30" } });
    await fireEvent.input(within(dlg).getByLabelText("Event end"), { target: { value: "12:00" } });
    const label = within(dlg).getByLabelText("Event label");
    await user.clear(label);
    await user.type(label, "Exam");
    await user.click(within(dlg).getByRole("button", { name: "Add event" }));
    expect(within(dlg).getByRole("list", { name: "One-off events" }).textContent).toContain("Exam");
    await user.click(within(dlg).getByRole("button", { name: "Save week" }));
    await waitFor(() => expect(m.addEvent).toHaveBeenCalledWith("2026-12-16", "09:30", "12:00", "Exam", "slate"));
    expect(m.setWeekBlocks).not.toHaveBeenCalled();
    // The exam is in the next week, which is shown afterwards.
    await waitFor(() => expect(m.weekAgenda).toHaveBeenLastCalledWith("2026-12-14"));
  });

  it("shows dated events in the grid, deletes them there and keeps them out of the weekly rows", async () => {
    const exam = block("2026-12-09", 2, "09:00", "12:00", "Exam", null, 5);
    m.weekAgenda.mockImplementation(async () => {
      const f = await import("./master-fixtures");
      return f.agendaFixture({ schedule: f.weekFixture({ blocks: [...f.weekFixture().blocks, exam] }) });
    });
    const user = await setup();
    expect(screen.getByText("Exam")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: /Edit week/ }));
    let dlg = screen.getByRole("dialog");
    expect(within(dlg).getAllByLabelText("Label")).toHaveLength(3);
    await user.click(within(dlg).getByRole("button", { name: "Remove Exam on Wed 9 Dec 2026" }));
    await user.click(within(dlg).getByRole("button", { name: "Save week" }));
    await waitFor(() => expect(m.deleteEvent).toHaveBeenCalledWith(5));
    expect(m.setWeekBlocks).not.toHaveBeenCalled();

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await user.click(screen.getByRole("button", { name: "Delete Exam" }));
    dlg = screen.getByRole("alertdialog", { name: "Delete event?" });
    expect(dlg.textContent).toContain("Wed 9 Dec 2026");
    await user.click(within(dlg).getByRole("button", { name: "Delete" }));
    expect(m.deleteEvent).toHaveBeenLastCalledWith(5);
  });

  it("hides the Due strip when the week has no date-only deadlines", async () => {
    await setup();
    expect(screen.queryByRole("rowheader", { name: "Due" })).toBeNull();
  });
});

describe("Calendar schedule bits", () => {
  it("lists the day's commitments and marks days with commitments (one call per month)", async () => {
    m.dayDetail.mockImplementation(async (date: string) => ({
      date, stat: day(date), occurrences: [], completedThatDay: [],
      commitments: [block(date, 5, "07:00", "15:00", "Work"), block(date, 5, "22:00", "02:00", "Night shift")],
    }));
    m.commitmentsBetween.mockResolvedValue([block("2026-12-11", 4, "07:00", "15:00", "Work")]);
    render(CalendarView);
    expect(await screen.findByText("Work 07:00–15:00")).toBeTruthy();
    expect(screen.getByText("Night shift 22:00–02:00")).toBeTruthy();
    expect(screen.getByText("(ends next day)")).toBeTruthy();
    expect(m.commitmentsBetween).toHaveBeenCalledTimes(1);
    expect(m.commitmentsBetween).toHaveBeenCalledWith("2026-11-30", "2027-01-03");
    await waitFor(() => expect(document.querySelector('[data-date="2026-12-11"] .cal-commit')).toBeTruthy());
    expect(document.querySelector('[data-date="2026-12-12"] .cal-commit')).toBeNull();
  });
});

describe("scheduleModel", () => {
  it("lays out overnight blocks as continuing into the next day and expands the axis", () => {
    const l = layoutWeek("2026-12-07", [block("2026-12-08", 1, "22:00", "02:00", "Night"), block("2026-12-08", 1, "09:00", "10:00", "A")]);
    expect(l.startHour).toBe(0);
    const night = l.segments.filter((s) => s.label === "Night");
    expect(night.map((s) => [s.day, s.startMin, s.endMin, s.continuesNext, s.continuedFrom])).toEqual([
      [1, 22 * 60, 24 * 60, true, false],
      [2, 0, 120, false, true],
    ]);
    expect(layoutWeek("2026-12-07", [block("2026-12-08", 1, "09:00", "10:00", "A")]).startHour).toBe(6);
    // A Sunday-night event from the previous week shows on Monday until it ends.
    const carry = layoutWeek("2026-12-14", [block("2026-12-13", 6, "20:00", "09:00", "Shift")]).segments;
    expect(carry).toHaveLength(1);
    expect(carry[0]).toMatchObject({ day: 0, startMin: 0, endMin: 9 * 60, continuedFrom: true });
  });

  it("ends the hour range at 22:00 unless something runs later", () => {
    expect(layoutWeek("2026-12-07", [block("2026-12-08", 1, "09:00", "10:00", "A")]).endHour).toBe(22);
    expect(layoutWeek("2026-12-07", [block("2026-12-08", 1, "21:00", "22:30", "A")]).endHour).toBe(23);
    expect(layoutWeek("2026-12-07", [block("2026-12-08", 1, "22:00", "02:00", "Night")]).endHour).toBe(24);
    expect(layoutWeek("2026-12-07", [block("2026-12-09", 2, "09:00", "12:00", "Exam", null, 5)]).segments[0].eventId).toBe(5);
  });

  it("reads typed dates as the next matching day", () => {
    const today = "2026-12-15"; // Tuesday
    const cases: [string, string | null][] = [
      ["16", "2026-12-16"], ["16th", "2026-12-16"], [" 15th ", "2026-12-15"], ["14", "2027-01-14"], ["1st", "2027-01-01"],
      ["31", "2026-12-31"], ["16 dec", "2026-12-16"], ["Dec 16", "2026-12-16"], ["december 16th", "2026-12-16"],
      ["16th of December", "2026-12-16"], ["16 Dec, 2027", "2027-12-16"], ["1 jan", "2027-01-01"], ["sept 3", "2027-09-03"],
      ["30 feb", null], ["29 feb", "2028-02-29"], ["16/12", "2026-12-16"], ["16.12.", "2026-12-16"], ["3/1", "2027-01-03"],
      ["12/16", "2026-12-16"], ["16/12/27", "2027-12-16"], ["13/13", null], ["2026-12-16", "2026-12-16"], ["2026-02-30", null],
      ["today", today], ["Tomorrow", "2026-12-16"], ["", null], ["next week", null], ["de 16", null], ["32", null], ["0", null],
    ];
    for (const [text, want] of cases) expect(parseDayInput(text, today), text).toBe(want);
    // Skips months without that day.
    expect(parseDayInput("31", "2027-02-01")).toBe("2027-03-31");
    expect(formatDayPreview("2026-12-16")).toBe("Wed 16 Dec 2026");
  });

  it("leaves dated events out of the weekly rows", () => {
    expect(toInputs([block("2026-12-08", 1, "09:00", "10:00", "A"), block("2026-12-09", 2, "09:00", "12:00", "Exam", null, 5)]).map((b) => b.label)).toEqual(["A"]);
  });

  it("validates blocks", () => {
    expect(validateBlocks([{ weekday: 0, start: "09:00", end: "09:00", label: "x", color: "slate" }])[0]).toMatch(/differ/);
    expect(validateBlocks([{ weekday: 0, start: "22:00", end: "06:00", label: "x", color: "slate" }])).toEqual({});
    expect(validateBlocks([{ weekday: 0, start: "09:00", end: "10:00", label: " ", color: "slate" }])[0]).toMatch(/label/);
    expect(shiftBlocks(0b1110000, "07:00", "15:00", " Work ").map((b) => b.weekday)).toEqual([4, 5, 6]);
    expect(shiftBlocks(1, "07:00", "15:00", "Work", "pink")[0].color).toBe("pink");
  });

  it("dates", () => {
    expect(isoMonday("2026-12-13")).toBe("2026-12-07");
    expect(isoMonday("2026-12-07")).toBe("2026-12-07");
    expect(sectionForDue("2026-12-12", "2026-12-12")).toBe("daily");
    expect(sectionForDue("2026-12-13", "2026-12-12")).toBe("weekly");
    expect(sectionForDue("2026-12-14", "2026-12-12")).toBe("monthly");
    expect(sectionForDue("2027-01-01", "2026-12-12")).toBe("monthly");
    expect(nextMatchingDate("2026-12-12", 1 << 4)).toBe("2026-12-18");
    expect(relativeDays("2027-01-01", "2026-12-12")).toBe("in 20 days");
  });
});
