import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, cleanup, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { makeApiMock } from "./widgetFixtures";
import { occ, settingsFixture, taskFixture } from "./widgetFixtures";
import { ApiError } from "../../src/services/api";
import { settings } from "../../src/stores/settings.svelte";
import TaskEditor from "../../src/features/tasks/TaskEditor.svelte";
import { buildNewTask, buildTaskUpdate, draftFromTask, newDraft, orderedWeekdays, validateDraft } from "../../src/features/tasks/editorModel";

const m = vi.hoisted(() => ({ ref: null as unknown as ReturnType<typeof makeApiMock> }));
vi.mock("../../src/services/api", async (orig) => {
  const actual = await orig<typeof import("../../src/services/api")>();
  const { makeApiMock } = await import("./widgetFixtures");
  m.ref = makeApiMock();
  return { ...actual, api: m.ref.api, onChange: m.ref.onChange };
});

beforeEach(() => { vi.clearAllMocks(); settings.value = settingsFixture(); });
afterEach(() => cleanup());

const baseSchedule = { frequency: "daily", recurring: true, weekdays: 0, monthDay: null, lastDayOfMonth: false, startDate: null, dueDate: null, dueTime: null, reminderTime: null };

describe("TaskEditor (create)", () => {
  it("Enter in the title saves the expected NewTask", async () => {
    const onsaved = vi.fn();
    const user = userEvent.setup();
    render(TaskEditor, { props: { onsaved } });
    const title = screen.getByRole("textbox", { name: "Task title" });
    expect(document.activeElement).toBe(title);
    await user.type(title, "  Water plants  {Enter}");
    expect(m.ref.api.createTask).toHaveBeenCalledTimes(1);
    expect(m.ref.api.createTask).toHaveBeenCalledWith({
      title: "Water plants", notes: "", section: "daily", priority: "normal", categoryId: null, schedule: baseSchedule,
    });
    expect(onsaved).toHaveBeenCalledWith(expect.objectContaining({ id: 77 }));
  });

  it("weekly with specific weekdays builds the weekday bitmask", async () => {
    const user = userEvent.setup();
    render(TaskEditor, { props: { initialSection: "daily" } });
    await user.click(screen.getByRole("radio", { name: "Weekly" }));
    await user.click(screen.getByRole("button", { name: "More options" }));
    await user.click(screen.getByRole("button", { name: "Monday" }));
    await user.click(screen.getByRole("button", { name: "Wednesday" }));
    await user.click(screen.getByRole("radio", { name: "High" }));
    await user.type(screen.getByRole("textbox", { name: "Task title" }), "Gym{Enter}");
    expect(m.ref.api.createTask).toHaveBeenCalledWith(expect.objectContaining({
      title: "Gym", section: "weekly", priority: "high",
      schedule: expect.objectContaining({ frequency: "weekly", recurring: true, weekdays: 0b101, monthDay: null }),
    }));
  });

  it("monthly on a specific day shows the short-month note and sends monthDay", async () => {
    const user = userEvent.setup();
    render(TaskEditor);
    await user.click(screen.getByRole("radio", { name: "Monthly" }));
    await user.click(screen.getByRole("button", { name: "More options" }));
    await user.click(screen.getByRole("radio", { name: "On day" }));
    await user.selectOptions(screen.getByRole("combobox", { name: "Day of month" }), "31");
    expect(screen.getByText("Shorter months use their last day.")).toBeTruthy();
    await user.type(screen.getByRole("textbox", { name: "Task title" }), "Pay rent{Enter}");
    expect(m.ref.api.createTask).toHaveBeenCalledWith(expect.objectContaining({
      section: "monthly",
      schedule: expect.objectContaining({ frequency: "monthly", monthDay: 31, lastDayOfMonth: false, weekdays: 0 }),
    }));
  });

  it("last day of month and one-off due date", async () => {
    const d = newDraft({ section: "monthly", priority: "normal", recurring: true });
    expect(buildNewTask({ ...d, title: "x", monthMode: "last", monthDay: 12 }).schedule).toMatchObject({ monthDay: null, lastDayOfMonth: true });
    const once = buildNewTask({ ...d, title: "x", frequency: "once", section: "weekly", dueDate: "2026-12-20", weekdays: 3 });
    expect(once.section).toBe("weekly");
    expect(once.schedule).toMatchObject({ frequency: "once", recurring: false, dueDate: "2026-12-20", weekdays: 0 });
  });

  it("Escape cancels without saving", async () => {
    const oncancel = vi.fn();
    const user = userEvent.setup();
    render(TaskEditor, { props: { oncancel } });
    await user.type(screen.getByRole("textbox", { name: "Task title" }), "Something");
    await user.keyboard("{Escape}");
    expect(oncancel).toHaveBeenCalledTimes(1);
    expect(m.ref.api.createTask).not.toHaveBeenCalled();
  });

  it("Shift+Enter in notes adds a newline; Enter saves", async () => {
    const user = userEvent.setup();
    render(TaskEditor);
    await user.type(screen.getByRole("textbox", { name: "Task title" }), "Shopping");
    const notes = screen.getByRole("textbox", { name: "Notes" }) as HTMLTextAreaElement;
    await user.click(notes);
    await user.keyboard("milk{Shift>}{Enter}{/Shift}eggs");
    expect(notes.value).toBe("milk\neggs");
    expect(m.ref.api.createTask).not.toHaveBeenCalled();
    await user.keyboard("{Enter}");
    expect(m.ref.api.createTask).toHaveBeenCalledWith(expect.objectContaining({ title: "Shopping", notes: "milk\neggs" }));
  });

  it("rejects an empty title client-side", async () => {
    const user = userEvent.setup();
    render(TaskEditor);
    await user.type(screen.getByRole("textbox", { name: "Task title" }), "   {Enter}");
    expect(m.ref.api.createTask).not.toHaveBeenCalled();
    expect(screen.getByText("Enter a title.")).toBeTruthy();
    expect(screen.getByRole("textbox", { name: "Task title" }).getAttribute("aria-invalid")).toBe("true");
  });

  it("shows backend validation errors inline", async () => {
    m.ref.api.createTask.mockRejectedValueOnce(new ApiError("invalid", "Start date is too far in the past"));
    const user = userEvent.setup();
    render(TaskEditor);
    await user.type(screen.getByRole("textbox", { name: "Task title" }), "X{Enter}");
    expect(await screen.findByText("Start date is too far in the past")).toBeTruthy();
  });

  it("creates a category inline and selects it", async () => {
    const user = userEvent.setup();
    render(TaskEditor);
    const select = await screen.findByRole("combobox", { name: "Category" });
    await screen.findByRole("option", { name: "Home" });
    await user.selectOptions(select, "__new");
    const name = screen.getByPlaceholderText("New category name");
    await user.type(name, "Garden{Enter}");
    expect(m.ref.api.createCategory).toHaveBeenCalledWith("Garden", null);
    expect(m.ref.api.createTask).not.toHaveBeenCalled();
    await user.type(screen.getByRole("textbox", { name: "Task title" }), "Weed{Enter}");
    expect(m.ref.api.createTask).toHaveBeenCalledWith(expect.objectContaining({ categoryId: 6 }));
  });

  it("compact mode: single line with section switch and expander", async () => {
    const user = userEvent.setup();
    render(TaskEditor, { props: { compact: true, initialSection: "weekly" } });
    expect(screen.queryByRole("textbox", { name: "Notes" })).toBeNull();
    expect(screen.getByRole("radio", { name: "Weekly" }).getAttribute("aria-checked")).toBe("true");
    await user.click(screen.getByRole("radio", { name: "Monthly" }));
    await user.click(screen.getByRole("button", { name: "More" }));
    expect(screen.getByRole("textbox", { name: "Notes" })).toBeTruthy();
    await user.type(screen.getByRole("textbox", { name: "Task title" }), "Backup{Enter}");
    expect(m.ref.api.createTask).toHaveBeenCalledWith(expect.objectContaining({ section: "monthly", schedule: expect.objectContaining({ frequency: "monthly" }) }));
  });
});

describe("TaskEditor (edit)", () => {
  it("this occurrence only: sends only the title", async () => {
    const task = taskFixture({ id: 4, title: "Gym" });
    const user = userEvent.setup();
    render(TaskEditor, { props: { mode: "edit", task, occurrence: occ({ id: 40, taskId: 4 }) } });
    const scope = screen.getByRole("radiogroup", { name: "Apply changes to" });
    await user.click(within(scope).getByRole("radio", { name: "This occurrence only" }));
    const title = screen.getByRole("textbox", { name: "Task title" });
    await user.clear(title);
    await user.type(title, "Gym (short){Enter}");
    expect(m.ref.api.updateTask).toHaveBeenCalledWith({
      taskId: 4, scope: "this_occurrence", occurrenceId: 40, title: "Gym (short)", notes: null, section: null,
      priority: null, categoryId: null, clearCategory: false, schedule: null,
    });
  });

  it("this and future: sends changed schedule", async () => {
    const task = taskFixture({ id: 4, title: "Gym" });
    const user = userEvent.setup();
    render(TaskEditor, { props: { mode: "edit", task, occurrence: occ({ id: 40, taskId: 4 }) } });
    await user.click(screen.getByRole("button", { name: "More options" }));
    await user.click(screen.getByRole("button", { name: "Saturday" }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    const u = m.ref.api.updateTask.mock.calls[0][0];
    expect(u).toMatchObject({ taskId: 4, scope: "this_and_future", occurrenceId: 40, title: null });
    expect(u.schedule).toMatchObject({ frequency: "daily", weekdays: 1 << 5 });
  });
});

describe("editorModel", () => {
  it("buildTaskUpdate returns null when nothing changed and clears categories", () => {
    const t = taskFixture({ categoryId: 5, categoryName: "Home" });
    expect(buildTaskUpdate(t, draftFromTask(t), "this_and_future", null)).toBeNull();
    const u = buildTaskUpdate(t, { ...draftFromTask(t), categoryId: null }, "this_and_future", null);
    expect(u).toMatchObject({ clearCategory: true, categoryId: null, schedule: null });
  });

  it("orders weekdays from the configured week start", () => {
    expect(orderedWeekdays(6).map((d) => d.short)).toEqual(["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]);
  });

  it("validates times and month days", () => {
    const d = newDraft({ section: "monthly", priority: "normal", recurring: true });
    const e = validateDraft({ ...d, title: "x", monthMode: "day", monthDay: 40, dueTime: "25:00" });
    expect(e.monthDay).toBeTruthy();
    expect(e.dueTime).toBeTruthy();
    expect(e.title).toBeUndefined();
  });
});
