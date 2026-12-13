import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, cleanup } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { makeApiMock } from "./widgetFixtures";
import { occ, settingsFixture, widgetView } from "./widgetFixtures";
import { insertionIndex, moveAmongVisible, moveItem, slotToIndex, taskOrder } from "../../src/features/widget/reorder";
import { settings } from "../../src/stores/settings.svelte";
import WidgetApp from "../../src/features/widget/WidgetApp.svelte";

const m = vi.hoisted(() => ({ ref: null as unknown as ReturnType<typeof makeApiMock> }));
vi.mock("../../src/services/api", async (orig) => {
  const actual = await orig<typeof import("../../src/services/api")>();
  const { makeApiMock } = await import("./widgetFixtures");
  m.ref = makeApiMock();
  return { ...actual, api: m.ref.api, onChange: m.ref.onChange };
});

describe("reorder helpers", () => {
  it("moveItem moves to the final index", () => {
    expect(moveItem([1, 2, 3, 4], 0, 2)).toEqual([2, 3, 1, 4]);
    expect(moveItem([1, 2, 3, 4], 3, 0)).toEqual([4, 1, 2, 3]);
    expect(moveItem([1, 2, 3], 1, 1)).toEqual([1, 2, 3]);
  });

  it("insertionIndex uses row midpoints", () => {
    const mids = [10, 30, 50];
    expect(insertionIndex(mids, 0)).toBe(0);
    expect(insertionIndex(mids, 20)).toBe(1);
    expect(insertionIndex(mids, 49)).toBe(2);
    expect(insertionIndex(mids, 99)).toBe(3);
  });

  it("slotToIndex accounts for the removed item", () => {
    expect(slotToIndex(0, 3)).toBe(2);
    expect(slotToIndex(2, 0)).toBe(0);
  });

  it("moveAmongVisible keeps hidden items in place", () => {
    // 2 is hidden (completed); move 1 below 3.
    expect(moveAmongVisible([1, 2, 3, 4], [1, 3, 4], 0, 1)).toEqual([3, 2, 1, 4]);
  });

  it("taskOrder dedupes task ids keeping first appearance", () => {
    const items = [occ({ id: 10, taskId: 1 }), occ({ id: 11, taskId: 2 }), occ({ id: 12, taskId: 1, fromEarlierPeriod: true })];
    expect(taskOrder(items)).toEqual([1, 2]);
  });
});

describe("keyboard reorder", () => {
  beforeEach(() => { vi.clearAllMocks(); m.ref.api.widgetView.mockImplementation(async () => widgetView()); });
  afterEach(() => cleanup());

  it("Alt+ArrowDown moves the focused row and emits reorderTasks with the new order", async () => {
    settings.value = settingsFixture();
    const user = userEvent.setup();
    render(WidgetApp);
    const row = await screen.findByRole("checkbox", { name: "Water the plants" });
    row.focus();
    await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
    expect(m.ref.api.reorderTasks).toHaveBeenCalledWith("daily", [2, 1, 3]);
    const names = screen.getAllByRole("checkbox").map((r) => r.getAttribute("aria-label"));
    expect(names.slice(0, 3)).toEqual(["Inbox zero", "Water the plants", "Stretch"]);
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Water the plants");
  });
});
