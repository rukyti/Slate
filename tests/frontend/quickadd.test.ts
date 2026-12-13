import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, cleanup, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { makeApiMock } from "./widgetFixtures";
import { settingsFixture } from "./widgetFixtures";
import { settings } from "../../src/stores/settings.svelte";
import QuickAddApp from "../../src/features/quickadd/QuickAddApp.svelte";

const m = vi.hoisted(() => ({ ref: null as unknown as ReturnType<typeof makeApiMock> }));
vi.mock("../../src/services/api", async (orig) => {
  const actual = await orig<typeof import("../../src/services/api")>();
  const { makeApiMock } = await import("./widgetFixtures");
  m.ref = makeApiMock();
  return { ...actual, api: m.ref.api, onChange: m.ref.onChange };
});

beforeEach(() => { vi.clearAllMocks(); settings.value = settingsFixture(); });
afterEach(() => cleanup());

describe("QuickAddApp", () => {
  it("Enter creates the task in the chosen section, then closes", async () => {
    const user = userEvent.setup();
    render(QuickAddApp);
    const input = await screen.findByRole("textbox", { name: "Task title" });
    await waitFor(() => expect(document.activeElement).toBe(input));
    await user.click(screen.getByRole("radio", { name: "Weekly" }));
    await user.type(input, "Book dentist{Enter}");
    expect(m.ref.api.createTask).toHaveBeenCalledWith(expect.objectContaining({ title: "Book dentist", section: "weekly" }));
    await waitFor(() => expect(m.ref.api.closeQuickAdd).toHaveBeenCalledTimes(1));
  });

  it("Escape cancels and closes without saving", async () => {
    const user = userEvent.setup();
    render(QuickAddApp);
    const input = await screen.findByRole("textbox", { name: "Task title" });
    await user.type(input, "Nope{Escape}");
    expect(m.ref.api.createTask).not.toHaveBeenCalled();
    expect(m.ref.api.closeQuickAdd).toHaveBeenCalledTimes(1);
    expect((await screen.findByRole("textbox", { name: "Task title" }) as HTMLInputElement).value).toBe("");
  });
});
