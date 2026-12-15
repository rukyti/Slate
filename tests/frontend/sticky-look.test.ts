// Appearance of the stickies: note style, high contrast and the shared palette.
import { describe, it, expect } from "vitest";
import { applyAppearance, applyStickyLook, resolveContrast, resolveNoteStyle } from "../../src/features/widget/theme";
import { NOTE_COLORS, swatchFor } from "../../src/features/notes/colors";
import { leftLabel, tasksLeft } from "../../src/features/widget/tabs";
import { occ, section, settingsFixture } from "./widgetFixtures";

describe("note style", () => {
  it("follows the theme like Sticky Notes' colour mode: light = colour body, dark = charcoal", () => {
    expect(resolveNoteStyle("theme", "light")).toBe("color");
    expect(resolveNoteStyle("theme", "dark")).toBe("dark");
    expect(resolveNoteStyle("color", "dark")).toBe("color");
    expect(resolveNoteStyle("dark", "light")).toBe("dark");
    expect(resolveNoteStyle(undefined, "light")).toBe("dark");
  });
});

describe("high contrast", () => {
  it("On always, Off never, Follow system only when the OS asks", () => {
    expect(resolveContrast("on", false)).toBe("more");
    expect(resolveContrast("off", true)).toBe("normal");
    expect(resolveContrast("system", true)).toBe("more");
    expect(resolveContrast("system", false)).toBe("normal");
    expect(resolveContrast(undefined, true)).toBe("more");
  });

  it("is set on <html> together with the note style", () => {
    const root = document.createElement("html");
    const a = { ...settingsFixture().appearance, theme: "system" as const, noteStyle: "theme" as const, highContrast: "on" as const };
    applyStickyLook(a, true, false, root);
    expect(root.dataset.noteStyle).toBe("dark");
    expect(root.dataset.contrast).toBe("more");
  });
});

describe("palette", () => {
  it("the main sticky takes its bar colour from the shared palette", () => {
    const root = document.createElement("html");
    applyAppearance({ ...settingsFixture().appearance, noteColor: "green" }, false, false, root);
    expect(root.style.getPropertyValue("--w-bar")).toBe(NOTE_COLORS.green.bar);
    expect(root.style.getPropertyValue("--w-bar-fg")).toBe(NOTE_COLORS.green.fg);
    expect(root.dataset.color).toBe("green");
  });

  it("labels name the colour each swatch shows; unknown values fall back to purple", () => {
    expect(Object.values(NOTE_COLORS).map((c) => c.label)).toEqual(["Yellow", "Green", "Pink", "Purple", "Blue", "Grey"]);
    expect(swatchFor(null)).toBe(NOTE_COLORS.purple);
  });
});

describe("task summary", () => {
  it("counts open tasks, overdue ones included", () => {
    const sec = section({
      section: "daily",
      items: [occ({ id: 1 }), occ({ id: 2, state: "completed" }), occ({ id: 3, state: "skipped" }), occ({ id: 4, state: "delayed" })],
      overdue: [occ({ id: 5, state: "overdue" })],
    });
    expect(tasksLeft(sec)).toBe(3);
    expect(leftLabel(sec)).toBe("3 left");
    expect(leftLabel(section({ section: "daily", items: [occ({ id: 1, state: "completed" })] }))).toBe("all done");
    expect(leftLabel(section({ section: "daily" }))).toBe("");
    expect(leftLabel(undefined)).toBe("");
  });
});
