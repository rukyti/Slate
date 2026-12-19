import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import { formatAccelerator } from "../../src/features/settings/shortcut";

vi.mock("../../src/services/api", async () => {
  const f = await import("./master-fixtures");
  return { api: f.makeApiMock(), onChange: vi.fn(async () => () => {}), ApiError: class extends Error {}, NAVIGATE_EVENT: "slate://navigate", CHANGE_EVENT: "slate://changed" };
});

import { api } from "../../src/services/api";
import { settings } from "../../src/stores/settings.svelte";
import SettingsView from "../../src/features/settings/SettingsView.svelte";
import { nav } from "../../src/features/dashboard/nav.svelte";
import BackupRestore from "../../src/features/settings/BackupRestore.svelte";
import { makeApiMock, settingsFixture } from "./master-fixtures";
import type { Settings } from "../../src/types";

const m = api as unknown as ReturnType<typeof makeApiMock>;
const k = (o: Partial<KeyboardEvent>) => ({ key: "", code: "", ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...o });

describe("formatAccelerator", () => {
  it("formats modifier combinations", () => {
    expect(formatAccelerator(k({ key: "n", code: "KeyN", ctrlKey: true, altKey: true }))).toBe("Ctrl+Alt+N");
    expect(formatAccelerator(k({ key: "S", code: "KeyS", ctrlKey: true, shiftKey: true }))).toBe("Ctrl+Shift+S");
    expect(formatAccelerator(k({ key: "1", code: "Digit1", metaKey: true, altKey: true }))).toBe("Alt+Super+1");
    expect(formatAccelerator(k({ key: "F9", code: "F9" }))).toBe("F9");
    expect(formatAccelerator(k({ key: "Control", code: "ControlLeft", ctrlKey: true }))).toBeNull();
    expect(formatAccelerator(k({ key: "a", code: "KeyA" }))).toBeNull();
    expect(formatAccelerator(k({ key: "A", code: "KeyA", shiftKey: true }))).toBeNull();
  });
});

describe("SettingsView", () => {
  beforeEach(() => { vi.clearAllMocks(); settings.value = settingsFixture(); nav.settingsTab = "general"; });
  afterEach(() => cleanup());

  it("auto-saves a switch with only that field changed", async () => {
    render(SettingsView);
    const sw = screen.getByRole("switch", { name: "Compact mode" });
    expect(sw.getAttribute("aria-checked")).toBe("false");
    expect(screen.queryByText(/^Saved/)).toBeNull();
    await fireEvent.click(sw);
    await waitFor(() => expect(m.updateSettings).toHaveBeenCalledTimes(1));
    const sent = m.updateSettings.mock.calls[0][0] as Settings;
    const expected = settingsFixture();
    expected.appearance.compact = true;
    expect(sent).toEqual(expected);
    expect(await screen.findByText(/^Saved \d/)).toBeTruthy();
  });

  it("applies a change to the latest stored settings, not this window's older copy", async () => {
    const stored = settingsFixture();
    stored.widget.locked = true; // changed elsewhere (tray) after this window loaded
    m.getSettings.mockResolvedValueOnce(stored);
    render(SettingsView);
    await fireEvent.click(screen.getByRole("switch", { name: "Compact mode" }));
    await waitFor(() => expect(m.updateSettings).toHaveBeenCalledTimes(1));
    const sent = m.updateSettings.mock.calls[0][0] as Settings;
    expect(sent.widget.locked).toBe(true);
    expect(sent.appearance.compact).toBe(true);
  });

  it("is a single page of groups, with no tabs", async () => {
    render(SettingsView);
    expect(screen.queryAllByRole("tab")).toEqual([]);
    expect(screen.getByText("Changes save automatically.")).toBeTruthy();
    const legends = Array.from(document.querySelectorAll(".set-group > legend")).map((l) => l.textContent);
    expect(legends).toEqual([
      "Startup", "System tray", "Keyboard shortcuts", "Appearance", "Sticky notes", "Widget",
      "Tasks", "Notifications", "Widget details", "Date & time", "Data & backup", "Export & import", "About",
    ]);
    for (const legend of legends) expect(screen.getByRole("group", { name: legend! })).toBeTruthy();
    expect(screen.getByRole("switch", { name: "Enable notifications" })).toBeTruthy();
    expect(screen.getByRole("switch", { name: "Automatic backups" })).toBeTruthy();
    expect(await screen.findByRole("button", { name: "Restore…" })).toBeTruthy();
    expect(screen.getByText(/works fully offline/)).toBeTruthy();
    // Shortcuts show as key caps.
    const caps = within(screen.getByRole("table", { name: "Global shortcuts" })).getAllByRole("row")[0].querySelectorAll("kbd");
    expect(Array.from(caps).map((k) => k.textContent)).toEqual(["Ctrl", "Alt", "N"]);
  });

  it("scrolls to the group named by an old section alias", async () => {
    const seen: string[] = [];
    const orig = Element.prototype.scrollIntoView;
    Element.prototype.scrollIntoView = function (this: Element) { seen.push(this.id); };
    try {
      nav.settingsTab = "data";
      render(SettingsView);
      await waitFor(() => expect(seen).toContain("set-data"));
      await waitFor(() => expect(nav.settingsTab).toBe("general"));
      nav.settingsTab = "about";
      await waitFor(() => expect(seen).toContain("set-about"));
    } finally {
      Element.prototype.scrollIntoView = orig;
    }
  });

  it("saves the retro settings controls", async () => {
    render(SettingsView);
    const pick = async (group: string, option: string) => {
      m.updateSettings.mockClear();
      await fireEvent.click(within(screen.getByRole("radiogroup", { name: group })).getByRole("radio", { name: option }));
      await waitFor(() => expect(m.updateSettings).toHaveBeenCalledTimes(1));
      return m.updateSettings.mock.calls[0][0] as Settings;
    };
    expect((await pick("Closing the window", "Quits")).general.closeAction).toBe("quit");
    expect((await pick("Tray icon opens", "Quick add")).general.trayClick).toBe("quick_add");
    expect((await pick("Tray icon opens", "Widget")).general.trayClick).toBe("widget");
    expect((await pick("Theme", "Dark")).appearance.theme).toBe("dark");
    expect((await pick("Theme", "System")).appearance.theme).toBe("system");
    expect((await pick("Screen tint", "Amber")).appearance.lcdTint).toBe("amber");
    expect((await pick("Screen tint", "Grey")).appearance.lcdTint).toBe("grey");
    expect((await pick("Text size", "Large")).appearance.fontSize).toBe("large");
    expect((await pick("Widget size", "Large")).widget.size).toBe("large");
    expect((await pick("Opens on", "Week")).widget.opensOn).toBe("weekly");
    expect((await pick("Note colour", "Blue")).appearance.noteColor).toBe("blue");
    expect((await pick("Note style", "Colour")).appearance.noteStyle).toBe("color");
    expect((await pick("High contrast", "On")).appearance.highContrast).toBe("on");
    m.updateSettings.mockClear();
    await fireEvent.click(screen.getByRole("switch", { name: "Animations" }));
    await waitFor(() => expect((m.updateSettings.mock.calls[0][0] as Settings).appearance.animations).toBe(false));
    m.updateSettings.mockClear();
    await fireEvent.click(screen.getByRole("switch", { name: "Show completed tasks" }));
    await waitFor(() => expect((m.updateSettings.mock.calls[0][0] as Settings).appearance.showCompleted).toBe(false));
    m.updateSettings.mockClear();
    await fireEvent.click(screen.getByRole("switch", { name: "Lock position" }));
    await waitFor(() => expect((m.updateSettings.mock.calls[0][0] as Settings).widget.locked).toBe(true));
    m.updateSettings.mockClear();
    await fireEvent.change(screen.getByLabelText("Placement"), { target: { value: "normal" } });
    await waitFor(() => expect((m.updateSettings.mock.calls[0][0] as Settings).widget.desktopMode).toBe("normal"));
  });

  it("Sticky notes: one swatch per palette colour, named as shown, the saved one checked", async () => {
    render(SettingsView);
    const group = screen.getByRole("radiogroup", { name: "Note colour" });
    const names = within(group).getAllByRole("radio").map((r) => r.textContent);
    expect(names).toEqual(["Yellow", "Green", "Pink", "Purple", "Blue", "Grey"]);
    expect(within(group).getByRole("radio", { name: "Yellow" }).getAttribute("aria-checked")).toBe("true");
    expect(screen.queryByLabelText("Note colour", { selector: "select" })).toBeNull();
  });

  it("moves between key options with the arrow keys", async () => {
    render(SettingsView);
    const group = screen.getByRole("radiogroup", { name: "Theme" });
    expect(within(group).getByRole("radio", { name: "Light" }).getAttribute("aria-checked")).toBe("true");
    await fireEvent.keyDown(group, { key: "ArrowRight" });
    await waitFor(() => expect((m.updateSettings.mock.calls[0][0] as Settings).appearance.theme).toBe("dark"));
  });

  it("shows validation errors from the backend inline", async () => {
    m.updateSettings.mockRejectedValueOnce(new Error("Daily reset time must be HH:MM"));
    render(SettingsView);
    const input = screen.getByLabelText("New day starts at") as HTMLInputElement;
    await fireEvent.change(input, { target: { value: "05:30" } });
    expect(await screen.findByText("Daily reset time must be HH:MM")).toBeTruthy();
  });

  it("captures a shortcut, tests it, then saves it", async () => {
    render(SettingsView);
    const field = screen.getByRole("button", { name: /^Quick add shortcut/ });
    await fireEvent.click(field);
    await fireEvent.keyDown(field, { key: "Control", code: "ControlLeft", ctrlKey: true });
    expect(m.testShortcut).not.toHaveBeenCalled();
    await fireEvent.keyDown(field, { key: "q", code: "KeyQ", ctrlKey: true, altKey: true });
    await waitFor(() => expect(m.testShortcut).toHaveBeenCalledWith("quick_add", "Ctrl+Alt+Q"));
    await waitFor(() => expect(m.updateSettings).toHaveBeenCalled());
    expect((m.updateSettings.mock.calls[0][0] as Settings).shortcuts.quickAdd).toBe("Ctrl+Alt+Q");
  });

  it("does not save a shortcut that fails the test", async () => {
    m.testShortcut.mockResolvedValueOnce({ action: "open_master", accelerator: "Ctrl+Alt+T", registered: false, error: "Already used by another application." });
    render(SettingsView);
    const field = screen.getByRole("button", { name: /^Open Slate shortcut/ });
    await fireEvent.click(field);
    await fireEvent.keyDown(field, { key: "t", code: "KeyT", ctrlKey: true, altKey: true });
    expect(await screen.findByText("Already used by another application.")).toBeTruthy();
    expect(m.updateSettings).not.toHaveBeenCalled();
  });
});

describe("backup restore", () => {
  beforeEach(() => vi.clearAllMocks());
  afterEach(() => cleanup());

  it("requires confirmation before restoring", async () => {
    render(BackupRestore);
    await fireEvent.click(await screen.findByRole("button", { name: "Restore…" }));
    expect(m.restoreBackup).not.toHaveBeenCalled();
    const dialog = screen.getByRole("alertdialog");
    expect(dialog.textContent).toContain("safety backup");
    await fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(m.restoreBackup).not.toHaveBeenCalled();

    await fireEvent.click(screen.getByRole("button", { name: "Restore…" }));
    await fireEvent.click(screen.getByRole("button", { name: "Restore backup" }));
    await waitFor(() => expect(m.restoreBackup).toHaveBeenCalledWith("slate-2026-12-11.db"));
    expect(await screen.findByText(/safety backup first/)).toBeTruthy();
  });
});
