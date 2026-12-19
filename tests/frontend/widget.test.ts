import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, waitFor, within, cleanup } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { makeApiMock } from "./widgetFixtures";
import { noteFixture, settingsFixture, widgetView } from "./widgetFixtures";
import { ApiError } from "../../src/services/api";
import { settings } from "../../src/stores/settings.svelte";
import { toast } from "../../src/components/toasts.svelte";
import WidgetApp from "../../src/features/widget/WidgetApp.svelte";

const m = vi.hoisted(() => ({ ref: null as unknown as ReturnType<typeof makeApiMock> }));
vi.mock("../../src/services/api", async (orig) => {
  const actual = await orig<typeof import("../../src/services/api")>();
  const { makeApiMock } = await import("./widgetFixtures");
  m.ref = makeApiMock();
  const { noteFixture } = await import("./widgetFixtures");
  Object.assign(m.ref.api, { saveNoteContent: vi.fn(async (id: number, html: string) => noteFixture({ id, contentHtml: html })) });
  return { ...actual, api: m.ref.api, onChange: m.ref.onChange };
});

async function setup(mutate?: (s: ReturnType<typeof settingsFixture>) => void) {
  const s = settingsFixture();
  mutate?.(s);
  m.ref.api.getSettings.mockResolvedValue(s);
  settings.value = s;
  const user = userEvent.setup();
  const r = render(WidgetApp);
  await screen.findByText("Water the plants");
  return { user, ...r };
}

const saveNoteContent = () => (m.ref.api as unknown as { saveNoteContent: ReturnType<typeof vi.fn> }).saveNoteContent;

beforeEach(() => {
  vi.clearAllMocks();
  m.ref.api.widgetView.mockImplementation(async () => widgetView());
});
afterEach(() => {
  cleanup();
  toast.dismiss();
});

describe("WidgetApp", () => {
  it("renders tabs with counts, the date readout, progress and the overdue group", async () => {
    await setup();
    const tabs = screen.getAllByRole("tab");
    expect(tabs.map((t) => t.textContent?.trim())).toEqual(["Today", "Week", "Month"]);
    expect(screen.getByRole("tab", { name: /Today/ }).getAttribute("aria-selected")).toBe("true");
    expect(screen.getByRole("tab", { name: /This week/ }).getAttribute("aria-selected")).toBe("false");
    expect(screen.getByRole("tab", { name: "This week, 0 of 1 done" })).toBeTruthy();
    expect(screen.getByText("1/3")).toBeTruthy();
    expect(screen.getByText(/Saturday/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "1 overdue from earlier" })).toBeTruthy();
    const bars = screen.getAllByRole("progressbar");
    expect(bars).toHaveLength(1);
    expect(bars[0].getAttribute("aria-valuenow")).toBe("33");
    expect(bars[0].getAttribute("aria-valuetext")).toBe("1 of 3 done");
  });

  it("shows one section at a time and switches with tabs (click and arrow keys)", async () => {
    const { user } = await setup();
    expect(screen.queryByText("Review budget")).toBeNull();
    await user.click(screen.getByRole("tab", { name: /This week/ }));
    expect(screen.getByText("Review budget")).toBeTruthy();
    expect(screen.queryByText("Water the plants")).toBeNull();
    expect(screen.getByRole("tabpanel").getAttribute("aria-labelledby")).toBe("tab-weekly");
    screen.getByRole("tab", { name: /This week/ }).focus();
    await user.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: /This month/ }).getAttribute("aria-selected")).toBe("true");
    expect(screen.getByText("Nothing this month")).toBeTruthy();
    expect(document.activeElement?.id).toBe("tab-monthly");
    await user.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: /Today/ }).getAttribute("aria-selected")).toBe("true");
    expect(screen.getByText("Water the plants")).toBeTruthy();
  });

  it("opens on the tab chosen in settings (opensOn)", async () => {
    const s = settingsFixture();
    s.widget.opensOn = "weekly";
    m.ref.api.getSettings.mockResolvedValue(s);
    settings.value = s;
    render(WidgetApp);
    await screen.findByText("Review budget");
    expect(screen.getByRole("tab", { name: /This week/ }).getAttribute("aria-selected")).toBe("true");
    expect(screen.queryByText("Water the plants")).toBeNull();
  });

  it("hides the progress readout when showProgress is off", async () => {
    await setup((s) => { s.appearance.showProgress = false; });
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(screen.queryByText("1/3")).toBeNull();
  });

  it("completes with one click, shows an undo toast, and undo uncompletes", async () => {
    const { user } = await setup();
    const row = screen.getByRole("checkbox", { name: "Water the plants" });
    await user.click(within(row).getByTestId("row-check"));
    expect(m.ref.api.completeOccurrence).toHaveBeenCalledTimes(1);
    expect(m.ref.api.completeOccurrence).toHaveBeenCalledWith(1);
    expect(row.classList.contains("completed")).toBe(true);
    expect(row.getAttribute("aria-checked")).toBe("true");
    await screen.findByText("Completed");
    await user.click(screen.getByRole("button", { name: "Undo" }));
    expect(m.ref.api.uncompleteOccurrence).toHaveBeenCalledWith(1);
  });

  it("ignores a second click while the first toggle is still running", async () => {
    const { user } = await setup();
    let finish!: () => void;
    m.ref.api.completeOccurrence.mockImplementationOnce(() => new Promise((r) => { finish = () => r(undefined as never); }));
    const check = within(screen.getByRole("checkbox", { name: "Water the plants" })).getByTestId("row-check");
    await user.click(check);
    await user.click(check);
    expect(m.ref.api.completeOccurrence).toHaveBeenCalledTimes(1);
    expect(m.ref.api.uncompleteOccurrence).not.toHaveBeenCalled();
    finish();
  });

  it("marks completed rows with the completed class", async () => {
    await setup();
    const row = screen.getByRole("checkbox", { name: "Inbox zero" });
    expect(row.classList.contains("completed")).toBe(true);
    expect(screen.getByRole("checkbox", { name: "Stretch" }).classList.contains("completed")).toBe(false);
  });

  it("hides completed rows when showCompleted is off", async () => {
    await setup((s) => { s.appearance.showCompleted = false; });
    expect(screen.queryByText("Inbox zero")).toBeNull();
    expect(screen.getByText("Stretch")).toBeTruthy();
  });

  it("Space on a focused row toggles completion", async () => {
    const { user } = await setup();
    screen.getByRole("checkbox", { name: "Stretch" }).focus();
    await user.keyboard(" ");
    expect(m.ref.api.completeOccurrence).toHaveBeenCalledWith(3);
  });

  it("Delete archives with undo (restore)", async () => {
    const { user } = await setup();
    screen.getByRole("checkbox", { name: "Stretch" }).focus();
    await user.keyboard("{Delete}");
    expect(m.ref.api.archiveTask).toHaveBeenCalledWith(3);
    await screen.findByText("Archived");
    await user.click(screen.getByRole("button", { name: "Undo" }));
    expect(m.ref.api.restoreTask).toHaveBeenCalledWith(3);
  });

  it("right-click opens the menu; Delete asks for confirmation first", async () => {
    const { user } = await setup();
    await user.pointer({ keys: "[MouseRight]", target: screen.getByRole("checkbox", { name: "Stretch" }) });
    const menu = await screen.findByRole("menu");
    await user.click(within(menu).getByRole("menuitem", { name: "Delete…" }));
    expect(m.ref.api.deleteTask).not.toHaveBeenCalled();
    const dlg = await screen.findByRole("alertdialog");
    await user.click(within(dlg).getByRole("button", { name: "Delete" }));
    expect(m.ref.api.deleteTask).toHaveBeenCalledWith(3);
  });

  it("context menu priority submenu calls setPriority", async () => {
    const { user } = await setup();
    await user.pointer({ keys: "[MouseRight]", target: screen.getByRole("checkbox", { name: "Water the plants" }) });
    const menu = await screen.findByRole("menu");
    await user.click(within(menu).getByRole("menuitem", { name: "Change priority" }));
    const high = within(menu).getByRole("menuitemcheckbox", { name: "High" });
    expect(within(menu).getByRole("menuitemcheckbox", { name: "Normal" }).getAttribute("aria-checked")).toBe("true");
    await user.click(high);
    expect(m.ref.api.setPriority).toHaveBeenCalledWith(1, "high");
  });

  it("refetches on slate://changed (debounced)", async () => {
    const before = m.ref.changeHandlers.length;
    await setup();
    expect(m.ref.api.widgetView).toHaveBeenCalledTimes(1);
    for (const h of m.ref.changeHandlers.slice(before)) {
      h({ revision: 2, scopes: ["occurrences"] });
      h({ revision: 3, scopes: ["occurrences"] });
    }
    await waitFor(() => expect(m.ref.api.widgetView).toHaveBeenCalledTimes(2));
    // A note autosave does not reload the tasks.
    for (const h of m.ref.changeHandlers.slice(before)) h({ revision: 4, scopes: ["notes"] });
    await new Promise((r) => setTimeout(r, 80));
    expect(m.ref.api.widgetView).toHaveBeenCalledTimes(2);
  });

  it("shows a recovery state when the database is unavailable", async () => {
    m.ref.api.widgetView.mockRejectedValue(new ApiError("unavailable", "database could not be opened"));
    settings.value = settingsFixture();
    const user = userEvent.setup();
    render(WidgetApp);
    const btn = await screen.findByRole("button", { name: "Open Slate" });
    await user.click(btn);
    expect(m.ref.api.openMaster).toHaveBeenCalledWith("settings");
  });

  it("the + key opens the inline quick add and Enter creates the task", async () => {
    const { user } = await setup();
    await user.click(screen.getByRole("button", { name: "Add a task" }));
    const input = await screen.findByPlaceholderText("Add a task");
    await user.type(input, "Call mum{Enter}");
    expect(m.ref.api.createTask).toHaveBeenCalledTimes(1);
    expect(m.ref.api.createTask.mock.calls[0][0]).toMatchObject({ title: "Call mum", section: "daily" });
    await user.keyboard("{Escape}");
    expect(screen.queryByPlaceholderText("Add a task")).toBeNull();
    expect(screen.getByRole("button", { name: "Add a task" })).toBeTruthy();
  });

  it("title bar: + on the left; dashboard, minimise, more and close on the right, in that order", async () => {
    const { container } = await setup();
    const keys = [...container.querySelectorAll("header.bar button")].map((b) => b.getAttribute("aria-label"));
    expect(keys).toEqual(["Add a task", "Open dashboard", "Minimise", "More options", "Close"]);
    expect(container.querySelector("header.bar")?.hasAttribute("data-tauri-drag-region")).toBe(true);
  });

  it("the task key reads as the date line: weekday, date and done count", async () => {
    await setup();
    const line = document.querySelector(".tasks-toggle time")!.parentElement!;
    expect(line.textContent?.replace(/\s+/g, " ").trim()).toMatch(/^Tasks: Saturday 12 \S+ · 1\/3 done$/);
  });

  it("Minimise minimises the widget; Close hides it", async () => {
    const { user } = await setup();
    await user.click(screen.getByRole("button", { name: "Minimise" }));
    expect(m.ref.api.minimizeWidget).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "Close" }));
    expect(m.ref.api.setWidgetVisible).toHaveBeenCalledWith(false);
  });

  it("the title bar + opens the inline add row on the current tab", async () => {
    const { user } = await setup();
    await user.click(screen.getByRole("tab", { name: /This week/ }));
    await user.click(screen.getByRole("button", { name: "Add a task" }));
    const input = await screen.findByPlaceholderText("Add a task");
    await waitFor(() => expect(document.activeElement).toBe(input));
    await user.type(input, "Plan trip{Enter}");
    expect(m.ref.api.createTask.mock.calls[0][0]).toMatchObject({ title: "Plan trip", section: "weekly" });
  });

  it("Open dashboard key and menu entries call the API", async () => {
    const { user } = await setup();
    await user.click(screen.getByRole("button", { name: "Open dashboard" }));
    expect(m.ref.api.switchToDashboard).toHaveBeenCalledWith("overview");
    await user.click(screen.getByRole("button", { name: "More options" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Open dashboard" })).toBeTruthy();
    await user.click(within(menu).getByRole("menuitem", { name: "Open dashboard beside sticky" }));
    expect(m.ref.api.openMaster).toHaveBeenCalledWith(null);
  });

  it("hides the resize grip and drag region when locked", async () => {
    const { container } = await setup((s) => { s.widget.locked = true; });
    expect(container.querySelector(".grip")).toBeNull();
    expect(container.querySelector("[data-tauri-drag-region]")).toBeNull();
    expect(screen.getByRole("button", { name: "Unlock widget position" })).toBeTruthy();
  });

  it("the task section is a disclosure: expanded by default, collapsing is saved in settings", async () => {
    const { user } = await setup();
    const toggle = screen.getByRole("button", { name: /^Tasks/ });
    expect(toggle.textContent?.replace(/\s+/g, " ").trim()).toMatch(/^Tasks: Saturday 12 \S+ · 1\/3 done$/);
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    const region = document.getElementById(toggle.getAttribute("aria-controls")!)!;
    expect(region.hidden).toBe(false);
    await user.click(toggle);
    expect(m.ref.api.updateSettings).toHaveBeenCalledTimes(1);
    expect(m.ref.api.updateSettings.mock.calls[0][0].widget.tasksOpen).toBe(false);
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(region.hidden).toBe(true);
  });

  it("starts collapsed when settings say so; + expands it and opens the add row", async () => {
    const { user } = await setup((s) => { s.widget.tasksOpen = false; });
    const toggle = screen.getByRole("button", { name: /^Tasks/ });
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(screen.getByRole("textbox", { name: "Sticky note text" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Add a task" }));
    expect(m.ref.api.updateSettings.mock.calls.at(-1)![0].widget.tasksOpen).toBe(true);
    expect(await screen.findByPlaceholderText("Add a task")).toBeTruthy();
  });

  it("free text below the tasks: shows the stored note and autosaves edits", async () => {
    m.ref.api.getWidgetNote.mockResolvedValueOnce({ ...(await m.ref.api.saveWidgetNote("<div>Pack bag</div>")) });
    m.ref.api.saveWidgetNote.mockClear();
    await setup();
    const text = screen.getByRole("textbox", { name: "Sticky note text" });
    await waitFor(() => expect(text.innerHTML).toBe("<div>Pack bag</div>"));
    text.innerHTML = "<div>Pack bag and charger</div>";
    text.dispatchEvent(new Event("input", { bubbles: true }));
    text.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
    await waitFor(() => expect(saveNoteContent()).toHaveBeenCalledWith(40, "<div>Pack bag and charger</div>"));
    expect(m.ref.api.saveWidgetNote).not.toHaveBeenCalled();
  });

  it("a switch to another note drops pending edits instead of saving them there", async () => {
    m.ref.api.getWidgetNote.mockResolvedValueOnce(noteFixture({ id: 40, contentHtml: "<div>Pack bag</div>" }));
    const before = m.ref.changeHandlers.length;
    await setup();
    const text = screen.getByRole("textbox", { name: "Sticky note text" });
    await waitFor(() => expect(text.innerHTML).toBe("<div>Pack bag</div>"));
    text.innerHTML = "<div>Pack bag and charger</div>";
    text.dispatchEvent(new Event("input", { bubbles: true }));
    m.ref.api.getWidgetNote.mockResolvedValueOnce(noteFixture({ id: 41, contentHtml: "<div>Other</div>" }));
    for (const h of m.ref.changeHandlers.slice(before)) h({ revision: 2, scopes: ["notes"] });
    await waitFor(() => expect(text.innerHTML).toBe("<div>Other</div>"));
    await new Promise((r) => setTimeout(r, 600));
    expect(saveNoteContent()).not.toHaveBeenCalled();
  });

  it("only the newest note reload is shown", async () => {
    m.ref.api.getWidgetNote.mockResolvedValueOnce(noteFixture({ id: 40, contentHtml: "<div>v1</div>" }));
    const before = m.ref.changeHandlers.length;
    await setup();
    const text = screen.getByRole("textbox", { name: "Sticky note text" });
    await waitFor(() => expect(text.innerHTML).toBe("<div>v1</div>"));
    let slow: (n: ReturnType<typeof noteFixture>) => void = () => {};
    m.ref.api.getWidgetNote
      .mockImplementationOnce(() => new Promise((r) => (slow = r)))
      .mockResolvedValueOnce(noteFixture({ id: 40, contentHtml: "<div>v3</div>", updatedAt: "2026-12-12T10:02:00Z" }));
    const handlers = m.ref.changeHandlers.slice(before);
    for (const h of handlers) h({ revision: 2, scopes: ["notes"] });
    for (const h of handlers) h({ revision: 3, scopes: ["notes"] });
    await waitFor(() => expect(text.innerHTML).toBe("<div>v3</div>"));
    slow(noteFixture({ id: 40, contentHtml: "<div>v2</div>", updatedAt: "2026-12-12T10:01:00Z" }));
    await new Promise((r) => setTimeout(r, 10));
    expect(text.innerHTML).toBe("<div>v3</div>");
  });

  it("an untouched sticky creates no note", async () => {
    await setup();
    const text = screen.getByRole("textbox", { name: "Sticky note text" });
    await waitFor(() => expect(text.getAttribute("contenteditable")).toBe("true"));
    text.dispatchEvent(new Event("input", { bubbles: true }));
    text.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
    await new Promise((r) => setTimeout(r, 10));
    expect(m.ref.api.saveWidgetNote).not.toHaveBeenCalled();
  });
});
