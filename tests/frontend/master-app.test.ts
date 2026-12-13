import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";

const navHandlers: ((e: { payload: unknown }) => void)[] = [];
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (_name: string, h: (e: { payload: unknown }) => void) => { navHandlers.push(h); return () => {}; }),
}));
const win = vi.hoisted(() => ({
  minimize: vi.fn(async () => {}),
  toggleMaximize: vi.fn(async () => {}),
  close: vi.fn(async () => {}),
  isMaximized: vi.fn(async () => false),
}));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => win }));
vi.mock("../../src/services/api", async () => {
  const f = await import("./master-fixtures");
  return { api: f.makeApiMock(), onChange: vi.fn(async () => () => {}), ApiError: class extends Error {}, NAVIGATE_EVENT: "slate://navigate", CHANGE_EVENT: "slate://changed" };
});

import { api } from "../../src/services/api";
import MasterApp from "../../src/features/dashboard/MasterApp.svelte";
import { nav, parseRoute, parseView } from "../../src/features/dashboard/nav.svelte";
import { appInfoFixture, makeApiMock } from "./master-fixtures";

const m = api as unknown as ReturnType<typeof makeApiMock>;

describe("MasterApp", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    navHandlers.length = 0;
    nav.go("overview"); nav.closeTask(); nav.historyStatus = null; nav.tasksTab = "active"; nav.notesTab = "active"; nav.settingsTab = "general";
  });
  afterEach(() => cleanup());

  it("shows the recovery screen when the database failed to open", async () => {
    m.appInfo.mockResolvedValueOnce(appInfoFixture({ dbError: { code: "db_corrupt", message: "database disk image is malformed" } }));
    render(MasterApp);
    expect(await screen.findByText("Slate couldn’t open your data")).toBeTruthy();
    expect(screen.getByText("database disk image is malformed")).toBeTruthy();
    expect(screen.getByText("db_corrupt")).toBeTruthy();
    expect(screen.getByText(/has not been modified or replaced/)).toBeTruthy();
    expect(screen.queryByRole("navigation", { name: "Main" })).toBeNull();
    expect(m.overviewStats).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("button", { name: /Exit Slate/ }));
    expect(m.exitApp).toHaveBeenCalled();
  });

  it("renders a flat sidebar and follows navigate events", async () => {
    render(MasterApp);
    const navEl = await screen.findByRole("navigation", { name: "Main" });
    const items = within(navEl).getAllByRole("button").map((b) => b.textContent?.trim());
    expect(items).toEqual(["Overview", "Schedule", "Tasks", "Notes", "History", "Calendar", "Settings"]);
    expect(screen.getByRole("button", { name: "Overview" }).getAttribute("aria-current")).toBe("page");
    // No dropdown carets any more.
    expect(within(navEl).queryByRole("button", { name: /sections$/ })).toBeNull();
    expect(screen.getByRole("button", { name: /Switch to sticky view/ })).toBeTruthy();
    expect(screen.getByRole("button", { name: /Switch to (dark|light) mode/ })).toBeTruthy();

    await waitFor(() => expect(navHandlers.length).toBe(1));
    navHandlers[0]({ payload: { view: "settings" } });
    expect(await screen.findByRole("heading", { name: "Settings" })).toBeTruthy();
    navHandlers[0]({ payload: { view: "schedule" } });
    expect(await screen.findByRole("heading", { name: "Schedule" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Schedule" }).getAttribute("aria-current")).toBe("page");
    navHandlers[0]({ payload: { view: "tasks" } });
    expect(await screen.findByRole("heading", { name: "Active tasks" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Tasks" }).getAttribute("aria-current")).toBe("page");
  });

  it("maps the old history views onto History with a status chip", async () => {
    render(MasterApp);
    await screen.findByRole("navigation", { name: "Main" });
    await waitFor(() => expect(navHandlers.length).toBe(1));
    navHandlers[0]({ payload: { view: "completed" } });
    expect(await screen.findByRole("heading", { name: "History" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "History" }).getAttribute("aria-current")).toBe("page");
    const chips = screen.getByRole("radiogroup", { name: "Status" });
    expect(within(chips).getByRole("radio", { name: /^Completed/ }).getAttribute("aria-checked")).toBe("true");
    await waitFor(() => expect(m.queryLibrary).toHaveBeenCalledWith(expect.objectContaining({ status: "completed", pageSize: 50 })));

    navHandlers[0]({ payload: { view: "missed" } });
    await waitFor(() => expect(within(screen.getByRole("radiogroup", { name: "Status" })).getByRole("radio", { name: /^Missed/ }).getAttribute("aria-checked")).toBe("true"));

    // Opening History from the sidebar shows everything.
    await fireEvent.click(screen.getByRole("button", { name: "Overview" }));
    await fireEvent.click(screen.getByRole("button", { name: "History" }));
    await waitFor(() => expect(within(screen.getByRole("radiogroup", { name: "Status" })).getByRole("radio", { name: /^All/ }).getAttribute("aria-checked")).toBe("true"));
  });

  it("reaches the archive inside Tasks", async () => {
    render(MasterApp);
    await screen.findByRole("navigation", { name: "Main" });
    await waitFor(() => expect(navHandlers.length).toBe(1));
    navHandlers[0]({ payload: { view: "archive" } });
    expect(await screen.findByRole("heading", { name: "Archive" })).toBeTruthy();
    expect(screen.getByRole("tab", { name: "Archive" }).getAttribute("aria-selected")).toBe("true");
    await fireEvent.click(screen.getByRole("tab", { name: "Active" }));
    expect(await screen.findByRole("heading", { name: "Active tasks" })).toBeTruthy();
  });

  it("drives the window from the title bar keys", async () => {
    render(MasterApp);
    await screen.findByRole("navigation", { name: "Main" });
    await fireEvent.click(screen.getByRole("button", { name: "Minimise" }));
    expect(win.minimize).toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("button", { name: "Maximise" }));
    expect(win.toggleMaximize).toHaveBeenCalledTimes(1);
    await fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(win.close).toHaveBeenCalled();
    // Order: theme key, gap, then the sticky switch immediately left of the window keys.
    const bar = document.querySelector(".titlebar") as HTMLElement;
    const keys = [...bar.querySelectorAll("button")].map((b) => b.getAttribute("aria-label"));
    expect(keys.slice(-4)).toEqual(["Switch to sticky view", "Minimise", "Maximise", "Close"]);
    expect(keys[0]).toMatch(/^Switch to (light|dark) mode$/);
    expect(bar.querySelector(".tb-sep")?.nextElementSibling?.classList.contains("switch-sticky")).toBe(true);
    // Double-click on empty title bar space toggles maximise; on the search field it does not.
    expect(bar.getAttribute("data-tauri-drag-region")).not.toBeNull();
    await fireEvent.dblClick(bar);
    expect(win.toggleMaximize).toHaveBeenCalledTimes(2);
    await fireEvent.dblClick(screen.getByRole("button", { name: /Switch to sticky view/ }));
    expect(win.toggleMaximize).toHaveBeenCalledTimes(2);
    await fireEvent.click(screen.getByRole("button", { name: /Switch to sticky view/ }));
    expect(m.switchToSticky).toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("button", { name: /New task/ }));
    expect(await screen.findByRole("dialog", { name: "New task" })).toBeTruthy();
  });

  it("has New task and search in the sidebar and no status bar", async () => {
    render(MasterApp);
    await screen.findByRole("navigation", { name: "Main" });
    expect(screen.queryByRole("contentinfo", { name: "Status" })).toBeNull();
    expect(m.todayProgress).not.toHaveBeenCalled();
    const bar = document.querySelector(".titlebar") as HTMLElement;
    expect(within(bar).queryByRole("searchbox")).toBeNull();
    const search = screen.getByPlaceholderText("Search") as HTMLInputElement;
    expect(search.closest(".sidebar")).not.toBeNull();
    await fireEvent.keyDown(window, { key: "f", ctrlKey: true });
    expect(document.activeElement).toBe(search);
    await fireEvent.input(search, { target: { value: "gym" } });
    expect(nav.view).toBe("search");
    expect(await screen.findByRole("heading", { name: "Search results" })).toBeTruthy();
  });

  it("has a skip link to the main content and applies the text size", async () => {
    render(MasterApp);
    const skip = await screen.findByRole("link", { name: "Skip to content" });
    const main = document.getElementById("content")!;
    expect(main.tagName).toBe("MAIN");
    expect(skip.compareDocumentPosition(screen.getByRole("navigation", { name: "Main" })) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    await fireEvent.click(skip);
    expect(document.activeElement).toBe(main);
    await waitFor(() => expect(document.documentElement.dataset.fontSize).toBe("medium"));
  });

  it("parses views from hashes and aliases", () => {
    expect(parseView("#/calendar")).toBe("calendar");
    expect(parseView("#tasks")).toBe("tasks");
    expect(parseView("library")).toBe("tasks");
    expect(parseView("#nope")).toBeNull();
    expect(parseView("schedule")).toBe("schedule");
    expect(parseView("templates")).toBe("schedule");
    expect(parseRoute("completed")).toEqual({ view: "history", status: "completed" });
    expect(parseRoute("#skipped")).toEqual({ view: "history", status: "skipped" });
    expect(parseRoute("history")).toEqual({ view: "history", status: null });
    expect(parseRoute("archive")).toEqual({ view: "tasks", tasksTab: "archive" });
    expect(parseRoute("about")).toEqual({ view: "settings", settingsTab: "about" });
    expect(parseRoute("notes")).toEqual({ view: "notes", notesTab: "active" });
    expect(parseRoute("#/notes-archive")).toEqual({ view: "notes", notesTab: "archive" });
  });

  it("opens the Notes library from the sidebar and the notes-archive alias", async () => {
    render(MasterApp);
    await screen.findByRole("navigation", { name: "Main" });
    await fireEvent.click(screen.getByRole("button", { name: "Notes" }));
    expect(await screen.findByRole("heading", { name: "Notes" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Notes" }).getAttribute("aria-current")).toBe("page");
    expect(await screen.findByText("Shopping list")).toBeTruthy();
    expect(m.listNotes).toHaveBeenLastCalledWith({ search: null, archived: false });

    await waitFor(() => expect(navHandlers.length).toBe(1));
    navHandlers[0]({ payload: { view: "notes-archive" } });
    await waitFor(() => expect(screen.getByRole("tab", { name: "Archive" }).getAttribute("aria-selected")).toBe("true"));
    await waitFor(() => expect(m.listNotes).toHaveBeenLastCalledWith({ search: null, archived: true }));
    expect(nav.view).toBe("notes");
  });

  it("shows matching notes in the global search", async () => {
    m.listNotes.mockImplementation(async () => [
      { ...(await import("./master-fixtures")).note(5, { title: "Gym plan", contentText: "Gym plan\nLegs on Monday", color: "blue" }) },
    ]);
    render(MasterApp);
    await screen.findByRole("navigation", { name: "Main" });
    await fireEvent.input(screen.getByPlaceholderText("Search"), { target: { value: "gym" } });
    expect(await screen.findByRole("heading", { name: "Search results" })).toBeTruthy();
    const group = await screen.findByRole("region", { name: "Notes" });
    expect(m.listNotes).toHaveBeenCalledWith({ search: "gym", archived: false });
    expect(within(group).getByText("Legs on Monday")).toBeTruthy();
    await fireEvent.click(within(group).getByRole("button", { name: "Gym plan" }));
    expect(m.openNote).toHaveBeenCalledWith(5);
    expect(m.openNote).toHaveBeenCalledTimes(1);
  });
});
