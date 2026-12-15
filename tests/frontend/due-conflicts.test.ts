import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, cleanup, within, fireEvent, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { makeApiMock } from "./widgetFixtures";
import { occ, settingsFixture, taskFixture, widgetView } from "./widgetFixtures";
import type { Conflict } from "../../src/types";
import { settings } from "../../src/stores/settings.svelte";
import { setFormatPrefs } from "../../src/utils/format";
import TaskEditor from "../../src/features/tasks/TaskEditor.svelte";
import WidgetApp from "../../src/features/widget/WidgetApp.svelte";
import { applyDueDate, newDraft, nextDueDate } from "../../src/features/tasks/editorModel";
import { dueChip } from "../../src/features/widget/occurrenceMeta";

const m = vi.hoisted(() => ({ ref: null as unknown as ReturnType<typeof makeApiMock> }));
vi.mock("../../src/services/api", async (orig) => {
  const actual = await orig<typeof import("../../src/services/api")>();
  const { makeApiMock } = await import("./widgetFixtures");
  m.ref = makeApiMock();
  return { ...actual, api: m.ref.api, onChange: m.ref.onChange };
});

const block = { id: null, eventId: null, date: "2026-12-18", weekday: 4, start: "07:00", end: "15:00", label: "Work", color: "slate" as const, startUtc: "2026-12-18T07:00:00Z", endUtc: "2026-12-18T15:00:00Z" };
const overlap: Conflict = { kind: "overlaps", block, message: "Due 08:00 Fri falls during Work (07:00–15:00)" };
const sameDay: Conflict = { kind: "same_day", block, message: "You have Work (07:00–15:00) that day" };

beforeEach(() => {
  vi.clearAllMocks();
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 11, 12, 12, 0));
  settings.value = settingsFixture();
  setFormatPrefs({ time: "h24", date: "dmy" });
  m.ref.api.checkDeadline.mockResolvedValue([]);
});
afterEach(() => { cleanup(); vi.useRealTimers(); });

const dueDate = () => screen.getByLabelText("Due date") as HTMLInputElement;
const dueTime = () => screen.getByLabelText("Due time") as HTMLInputElement;

describe("TaskEditor due date", () => {
  it("a due date 20 days ahead makes a one-off shown under Monthly", async () => {
    const user = userEvent.setup();
    render(TaskEditor);
    await fireEvent.input(dueDate(), { target: { value: "2027-01-01" } });
    const showIn = screen.getByRole("radiogroup", { name: "Show in section" });
    expect(within(showIn).getByRole("radio", { name: "Monthly" }).getAttribute("aria-checked")).toBe("true");
    expect(screen.getByText(/Shows under This month & later \(picked from the due date\)/)).toBeTruthy();
    expect(screen.getByRole("radiogroup", { name: "Frequency" }).querySelector('[aria-checked="true"]')?.textContent).toBe("One-off");
    await user.type(screen.getByRole("textbox", { name: "Task title" }), "Uni assignment{Enter}");
    expect(m.ref.api.createTask).toHaveBeenCalledWith(expect.objectContaining({
      title: "Uni assignment", section: "monthly",
      schedule: expect.objectContaining({ frequency: "once", recurring: false, dueDate: "2027-01-01", dueTime: null }),
    }));
  });

  it("picks Daily for today and Weekly for later this week; the user can override", async () => {
    const user = userEvent.setup();
    render(TaskEditor);
    const showIn = () => screen.getByRole("radiogroup", { name: "Show in section" });
    await fireEvent.input(dueDate(), { target: { value: "2026-12-12" } });
    expect(within(showIn()).getByRole("radio", { name: "Daily" }).getAttribute("aria-checked")).toBe("true");
    await fireEvent.input(dueDate(), { target: { value: "2026-12-13" } });
    expect(within(showIn()).getByRole("radio", { name: "Weekly" }).getAttribute("aria-checked")).toBe("true");
    await user.click(within(showIn()).getByRole("radio", { name: "Daily" }));
    await fireEvent.input(dueDate(), { target: { value: "2027-01-01" } });
    expect(within(showIn()).getByRole("radio", { name: "Daily" }).getAttribute("aria-checked")).toBe("true");
  });

  it("clearing an automatic due date restores the previous recurrence", () => {
    const d = newDraft({ section: "daily", priority: "normal", recurring: true });
    const intent = { frequencyChosen: false, sectionChosen: false, autoOnceFrom: null };
    const a = applyDueDate(d, "2027-01-01", intent, "2026-12-12", 0);
    expect(a.draft).toMatchObject({ frequency: "once", recurring: false, section: "monthly" });
    const b = applyDueDate(a.draft, "", a.intent, "2026-12-12", 0);
    expect(b.draft).toMatchObject({ frequency: "daily", recurring: true, section: "daily", dueDate: "" });
    // A chosen recurring frequency keeps recurring.
    const c = applyDueDate({ ...d, frequency: "weekly", section: "weekly" }, "2027-01-01", { ...intent, frequencyChosen: true }, "2026-12-12", 0);
    expect(c.draft.frequency).toBe("weekly");
  });

  it("next due date for recurring tasks uses the next scheduled weekday", () => {
    const d = newDraft({ section: "weekly", priority: "normal", recurring: true });
    expect(nextDueDate({ ...d, weekdays: 1 << 4 }, "2026-12-12", 0)).toBeNull(); // needs a due time
    expect(nextDueDate({ ...d, weekdays: 1 << 4, dueTime: "08:00" }, "2026-12-12", 0)).toBe("2026-12-18");
    expect(nextDueDate({ ...d, frequency: "daily", dueTime: "08:00" }, "2026-12-12", 0)).toBe("2026-12-12");
    expect(nextDueDate({ ...d, frequency: "monthly", monthMode: "day", monthDay: 5, dueTime: "08:00" }, "2026-12-12", 0)).toBe("2027-01-05");
  });

  it("shows schedule conflicts for the due date/time", async () => {
    m.ref.api.checkDeadline.mockResolvedValue([overlap, sameDay]);
    render(TaskEditor);
    await fireEvent.input(dueDate(), { target: { value: "2026-12-18" } });
    await fireEvent.input(dueTime(), { target: { value: "08:00" } });
    expect(await screen.findByText(overlap.message)).toBeTruthy();
    expect(screen.getByText("Conflicts with your schedule:")).toBeTruthy();
    expect(screen.getByText(sameDay.message)).toBeTruthy();
    // Debounced: only the settled value is checked.
    expect(m.ref.api.checkDeadline).toHaveBeenCalledTimes(1);
    expect(m.ref.api.checkDeadline).toHaveBeenCalledWith("2026-12-18", "08:00");
  });

  it("checks recurring tasks against their next scheduled day", async () => {
    const user = userEvent.setup();
    m.ref.api.checkDeadline.mockResolvedValue([overlap]);
    render(TaskEditor);
    await user.click(screen.getByRole("radio", { name: "Weekly" }));
    expect(screen.queryByLabelText("Due date")).toBeNull();
    await user.click(screen.getByRole("button", { name: "More options" }));
    await user.click(screen.getByRole("button", { name: "Friday" }));
    await fireEvent.input(dueTime(), { target: { value: "08:00" } });
    expect(await screen.findByText(overlap.message)).toBeTruthy();
    expect(m.ref.api.checkDeadline).toHaveBeenLastCalledWith("2026-12-18", "08:00");
  });

  it("ignores stale responses and errors", async () => {
    let resolveFirst!: (c: Conflict[]) => void;
    m.ref.api.checkDeadline
      .mockImplementationOnce(() => new Promise<Conflict[]>((r) => { resolveFirst = r; }))
      .mockResolvedValueOnce([sameDay]);
    render(TaskEditor);
    await fireEvent.input(dueDate(), { target: { value: "2026-12-18" } });
    await waitFor(() => expect(m.ref.api.checkDeadline).toHaveBeenCalledTimes(1));
    await fireEvent.input(dueTime(), { target: { value: "08:00" } });
    expect(await screen.findByText(sameDay.message)).toBeTruthy();
    resolveFirst([overlap]);
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByText(overlap.message)).toBeNull();
    expect(screen.getByText(sameDay.message)).toBeTruthy();

    m.ref.api.checkDeadline.mockRejectedValueOnce(new Error("boom"));
    await fireEvent.input(dueTime(), { target: { value: "09:00" } });
    await waitFor(() => expect(m.ref.api.checkDeadline).toHaveBeenCalledTimes(3));
    expect(screen.queryByText("boom")).toBeNull();
    expect(screen.queryByText("Conflicts with your schedule:")).toBeNull();
  });

  it("editing a recurring task keeps it recurring and offers the due time only", async () => {
    render(TaskEditor, { props: { mode: "edit", task: taskFixture({ schedule: { ...taskFixture().schedule, dueTime: "17:00" } }) } });
    expect(screen.queryByLabelText("Due date")).toBeNull();
    expect(dueTime().value).toBe("17:00");
    expect(screen.getByRole("button", { name: "Use a date instead (one-off)" })).toBeTruthy();
  });
});

describe("Widget schedule bits", () => {
  it("renders today's commitments and conflict markers", async () => {
    const v = widgetView();
    v.commitmentsToday = [
      { ...block, date: "2026-12-12", start: "09:00", end: "17:00", label: "Work" },
      { ...block, date: "2026-12-12", start: "18:00", end: "19:00", label: "Gym class" },
    ];
    v.sections[0].items[0] = occ({ id: 1, title: "Water the plants", conflicts: [overlap] });
    m.ref.api.widgetView.mockResolvedValue(v);
    m.ref.api.getSettings.mockResolvedValue(settingsFixture());
    render(WidgetApp);
    await screen.findByText("Water the plants");
    const line = screen.getByTestId("commitments");
    expect(line.textContent).toBe("Work 09:00–17:00 · Gym class 18:00–19:00");
    expect(line.getAttribute("title")).toBe(line.textContent);
    const markers = screen.getAllByTestId("row-conflict");
    expect(markers).toHaveLength(1);
    expect(markers[0].getAttribute("title")).toBe(overlap.message);
  });

  it("hides the commitments line when there are none", async () => {
    m.ref.api.widgetView.mockResolvedValue(widgetView());
    render(WidgetApp);
    await screen.findByText("Water the plants");
    expect(screen.queryByTestId("commitments")).toBeNull();
  });

  it("due chips for one-off tasks", () => {
    const base = { frequency: "once" as const, section: "monthly" as const, periodStart: "2026-12-01", periodEnd: "2027-01-01" };
    const later = occ({ id: 5, ...base, effectiveDeadlineUtc: new Date(2027, 0, 2, 0, 0).toISOString() });
    expect(dueChip(later, { today: "2026-12-12" })?.text).toBe("Due Fri 1 Jan · in 20 d");
    const today = occ({ id: 6, ...base, hasDueTime: true, effectiveDeadlineUtc: new Date(2026, 11, 12, 17, 0).toISOString() });
    expect(dueChip(today, { today: "2026-12-12" })?.text).toBe("Due today 17:00");
    // No explicit due date: deadline is just the end of the section period.
    const plain = occ({ id: 7, ...base, effectiveDeadlineUtc: new Date(2027, 0, 1, 0, 0).toISOString() });
    expect(dueChip(plain, { today: "2026-12-12" })).toBeNull();
    expect(dueChip(occ({ id: 8 }), { today: "2026-12-12" })).toBeNull();
  });
});
