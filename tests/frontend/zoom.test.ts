import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import {
  applyAction, formatZoom, readStoredZoom, snapZoom, stepZoom, storageKey, windowKind, zoom, zoomActionForKey, ZoomController, ZOOM_STEPS,
} from "../../src/utils/zoom";

vi.mock("../../src/services/api", async () => {
  const f = await import("./master-fixtures");
  return { api: f.makeApiMock(), onChange: vi.fn(async () => () => {}), ApiError: class extends Error {}, NAVIGATE_EVENT: "slate://navigate", CHANGE_EVENT: "slate://changed" };
});

import { settings } from "../../src/stores/settings.svelte";
import SettingsView from "../../src/features/settings/SettingsView.svelte";
import { nav } from "../../src/features/dashboard/nav.svelte";
import { settingsFixture } from "./master-fixtures";

const k = (o: Partial<KeyboardEvent>) => ({ key: "", code: "", ctrlKey: false, metaKey: false, altKey: false, ...o });

describe("zoom steps", () => {
  it("steps up and down through the list and clamps at the ends", () => {
    expect(stepZoom(1, 1)).toBe(1.1);
    expect(stepZoom(1.1, 1)).toBe(1.25);
    expect(stepZoom(1, -1)).toBe(0.9);
    expect(stepZoom(0.67, -1)).toBe(0.5);
    expect(stepZoom(0.5, -1)).toBe(0.5);
    expect(stepZoom(2, 1)).toBe(2);
    expect(ZOOM_STEPS[0]).toBe(0.5);
    expect(ZOOM_STEPS[ZOOM_STEPS.length - 1]).toBe(2);
  });

  it("snaps odd values and rejects junk", () => {
    expect(snapZoom(1.3)).toBe(1.25);
    expect(snapZoom(9)).toBe(2);
    expect(snapZoom(0.1)).toBe(0.5);
    expect(snapZoom(NaN)).toBe(1);
    expect(snapZoom(-1)).toBe(1);
  });

  it("applies actions and formats percentages", () => {
    expect(applyAction(1.5, "in")).toBe(1.75);
    expect(applyAction(1.5, "out")).toBe(1.25);
    expect(applyAction(1.5, "reset")).toBe(1);
    expect(formatZoom(1.25)).toBe("125%");
    expect(formatZoom(0.67)).toBe("67%");
  });

  it("maps window labels to kinds", () => {
    expect(windowKind("master")).toBe("master");
    expect(windowKind("quickadd")).toBe("quickadd");
    expect(windowKind("note-12")).toBe("note");
    expect(windowKind("widget")).toBe("widget");
    expect(storageKey("note")).toBe("slate.zoom.note");
  });
});

describe("zoom keys", () => {
  it("matches Ctrl/Cmd with = + - 0, main row and numpad", () => {
    expect(zoomActionForKey(k({ key: "=", code: "Equal", ctrlKey: true }))).toBe("in");
    expect(zoomActionForKey(k({ key: "+", code: "Equal", ctrlKey: true }))).toBe("in");
    expect(zoomActionForKey(k({ key: "+", code: "NumpadAdd", ctrlKey: true }))).toBe("in");
    expect(zoomActionForKey(k({ key: "-", code: "Minus", ctrlKey: true }))).toBe("out");
    expect(zoomActionForKey(k({ key: "-", code: "NumpadSubtract", metaKey: true }))).toBe("out");
    expect(zoomActionForKey(k({ key: "0", code: "Digit0", ctrlKey: true }))).toBe("reset");
    expect(zoomActionForKey(k({ key: "0", code: "Numpad0", ctrlKey: true }))).toBe("reset");
  });

  it("ignores plain keys, Alt combinations and other letters", () => {
    expect(zoomActionForKey(k({ key: "=", code: "Equal" }))).toBeNull();
    expect(zoomActionForKey(k({ key: "-", code: "Minus", ctrlKey: true, altKey: true }))).toBeNull();
    expect(zoomActionForKey(k({ key: "n", code: "KeyN", ctrlKey: true }))).toBeNull();
    expect(zoomActionForKey(k({ key: "1", code: "Digit1", ctrlKey: true }))).toBeNull();
  });
});

describe("ZoomController", () => {
  beforeEach(() => { localStorage.clear(); document.documentElement.style.removeProperty("zoom"); });

  it("persists per window kind and falls back to CSS zoom outside Tauri", async () => {
    const z = new ZoomController();
    z.install("note-3");
    expect(z.factor).toBe(1);
    await z.zoomIn();
    expect(z.factor).toBe(1.1);
    expect(localStorage.getItem("slate.zoom.note")).toBe("1.1");
    expect(document.documentElement.style.getPropertyValue("zoom")).toBe("1.1");
    expect(document.querySelector(".zoom-hud")?.textContent).toBe("Zoom 110%");
    expect(document.querySelector(".zoom-hud")?.getAttribute("role")).toBe("status");
    await z.reset();
    expect(localStorage.getItem("slate.zoom.note")).toBeNull();
    expect(document.documentElement.style.getPropertyValue("zoom")).toBe("");
    z.dispose();
  });

  it("restores the stored factor and reacts to Ctrl+key and Ctrl+wheel", async () => {
    localStorage.setItem("slate.zoom.quickadd", "1.5");
    expect(readStoredZoom("quickadd")).toBe(1.5);
    const z = new ZoomController();
    z.install("quickadd");
    expect(z.factor).toBe(1.5);

    const ev = new KeyboardEvent("keydown", { key: "-", code: "Minus", ctrlKey: true, cancelable: true });
    window.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(true);
    await waitFor(() => expect(z.factor).toBe(1.25));

    window.dispatchEvent(new WheelEvent("wheel", { deltaY: -100, ctrlKey: true, cancelable: true }));
    await waitFor(() => expect(z.factor).toBe(1.5));
    // A small touchpad delta alone does not step.
    window.dispatchEvent(new WheelEvent("wheel", { deltaY: 10, ctrlKey: true, cancelable: true }));
    expect(z.factor).toBe(1.5);
    // Wheel without Ctrl scrolls as usual.
    const plain = new WheelEvent("wheel", { deltaY: 100, cancelable: true });
    window.dispatchEvent(plain);
    expect(plain.defaultPrevented).toBe(false);

    // A key a focused control already handled (e.g. shortcut capture) is left alone.
    const handled = new KeyboardEvent("keydown", { key: "0", code: "Digit0", ctrlKey: true, cancelable: true });
    handled.preventDefault();
    window.dispatchEvent(handled);
    expect(z.factor).toBe(1.5);
    z.dispose();
  });
});

describe("Settings > Appearance > Zoom", () => {
  beforeEach(() => { localStorage.clear(); settings.value = settingsFixture(); nav.settingsTab = "general"; zoom.kind = "master"; void zoom.set(1, { quiet: true }); });
  afterEach(() => cleanup());

  it("steps the dashboard zoom with -, + and Reset", async () => {
    render(SettingsView);
    const out = screen.getByRole("status", { name: "Dashboard zoom" });
    expect(out.textContent).toBe("100%");
    const reset = screen.getByRole("button", { name: "Reset" }) as HTMLButtonElement;
    expect(reset.disabled).toBe(true);

    await fireEvent.click(screen.getByRole("button", { name: "Zoom in" }));
    await waitFor(() => expect(out.textContent).toBe("110%"));
    expect(localStorage.getItem("slate.zoom.master")).toBe("1.1");
    expect(reset.disabled).toBe(false);

    await fireEvent.click(screen.getByRole("button", { name: "Zoom out" }));
    await fireEvent.click(screen.getByRole("button", { name: "Zoom out" }));
    await waitFor(() => expect(out.textContent).toBe("90%"));

    await fireEvent.click(reset);
    await waitFor(() => expect(out.textContent).toBe("100%"));
    expect(localStorage.getItem("slate.zoom.master")).toBeNull();
  });
});
