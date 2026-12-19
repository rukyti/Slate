import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, waitFor, cleanup, fireEvent } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { ChangeEvent, Note, NoteColor, Section } from "../../src/types";
import { toast } from "../../src/components/toasts.svelte";
import NoteApp from "../../src/features/notes/NoteApp.svelte";

function noteFixture(p: Partial<Note> = {}): Note {
  return {
    id: 7, title: "Groceries", contentHtml: "<div>Groceries</div><div>Buy milk today</div>", contentText: "Groceries\nBuy milk today",
    color: "purple", alwaysOnTop: false, tasksOpen: true, open: true, archived: false,
    createdAt: "2026-12-12T10:00:00Z", updatedAt: "2026-12-12T10:00:00Z", archivedAt: null,
    ...p,
  };
}

const m = vi.hoisted(() => ({
  ref: null as unknown as { api: Record<string, ReturnType<typeof vi.fn>>; onChange: ReturnType<typeof vi.fn>; handlers: ((e: ChangeEvent) => void)[] },
}));
vi.mock("../../src/services/api", async (orig) => {
  const actual = await orig<typeof import("../../src/services/api")>();
  const { settingsFixture, widgetView } = await import("./widgetFixtures");
  const handlers: ((e: ChangeEvent) => void)[] = [];
  const api = {
    getSettings: vi.fn(async () => settingsFixture()),
    getNote: vi.fn(async (_id: number): Promise<Note> => noteFixture()),
    saveNoteContent: vi.fn(async (id: number, html: string) => noteFixture({ id, contentHtml: html })),
    createNote: vi.fn(async (_c: NoteColor | null, _open: boolean, _near: number | null) => noteFixture({ id: 8 })),
    closeNote: vi.fn(async (_id: number) => {}),
    archiveNote: vi.fn(async (id: number) => noteFixture({ id, archived: true })),
    setNoteColor: vi.fn(async (id: number, color: NoteColor) => noteFixture({ id, color })),
    setNoteAlwaysOnTop: vi.fn(async (id: number, onTop: boolean) => noteFixture({ id, alwaysOnTop: onTop })),
    noteTextToTask: vi.fn(async (_id: number, text: string, section: Section) => ({ id: 99, title: text, section })),
    openMaster: vi.fn(async (_v: string | null) => {}),
    setNoteTasksOpen: vi.fn(async (id: number, open: boolean) => noteFixture({ id, tasksOpen: open })),
    widgetView: vi.fn(async () => widgetView()),
  };
  const onChange = vi.fn(async (h: (e: ChangeEvent) => void) => { handlers.push(h); return () => {}; });
  m.ref = { api, onChange, handlers };
  return { ...actual, api, onChange };
});

const api = () => m.ref.api;

async function setup(note: Partial<Note> = {}) {
  api().getNote.mockResolvedValue(noteFixture(note));
  const user = userEvent.setup();
  const r = render(NoteApp, { props: { id: 7 } });
  const editor = await screen.findByRole("textbox", { name: "Note text" });
  await waitFor(() => expect(editor.getAttribute("contenteditable")).toBe("true"));
  return { user, editor, ...r };
}

function selectText(editor: HTMLElement, word: string) {
  const walker = document.createTreeWalker(editor, NodeFilter.SHOW_TEXT);
  let n: Node | null;
  while ((n = walker.nextNode())) {
    const i = n.nodeValue!.indexOf(word);
    if (i >= 0) {
      const r = document.createRange();
      r.setStart(n, i);
      r.setEnd(n, i + word.length);
      window.getSelection()!.removeAllRanges();
      window.getSelection()!.addRange(r);
      return;
    }
  }
  throw new Error(`no ${word}`);
}

/** Simulates typing: edit the DOM as the browser would, then fire `input`. */
function typeInto(editor: HTMLElement, html: string) {
  editor.innerHTML = html;
  return fireEvent.input(editor);
}

beforeEach(() => {
  vi.clearAllMocks();
  m.ref.handlers.length = 0;
});
afterEach(() => {
  vi.useRealTimers();
  cleanup();
  toast.dismiss();
});

describe("NoteApp", () => {
  it("loads the note by id and renders its sanitised content", async () => {
    const { editor } = await setup({ contentHtml: '<div>Hi<img src=x onerror="alert(1)"><script>alert(2)</script></div><ul class="checklist"><li data-checked="true">done</li></ul>' });
    expect(api().getNote).toHaveBeenCalledWith(7);
    expect(editor.innerHTML).toBe('<div>Hi</div><ul class="checklist"><li data-checked="true">done</li></ul>');
    expect(editor.getAttribute("aria-multiline")).toBe("true");
    expect(editor.getAttribute("contenteditable")).toBe("true");
    expect(screen.getByRole("button", { name: "New note" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Note menu" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Close note" })).toBeTruthy();
    expect(document.title).toBe("Groceries - Note");
  });

  it("shows the placeholder state when the note is empty", async () => {
    api().getNote.mockResolvedValue(noteFixture({ contentHtml: "", contentText: "", title: "" }));
    render(NoteApp, { props: { id: 7 } });
    const editor = await screen.findByRole("textbox");
    await waitFor(() => expect(editor.getAttribute("contenteditable")).toBe("true"));
    await waitFor(() => expect(editor.classList.contains("empty")).toBe(true));
    expect(editor.dataset.placeholder).toBe("Take a note…");
    await typeInto(editor, "<div>x</div>");
    expect(editor.classList.contains("empty")).toBe(false);
  });

  it("explains a missing note", async () => {
    const { ApiError } = await import("../../src/services/api");
    api().getNote.mockRejectedValue(new ApiError("not_found", "Note not found"));
    render(NoteApp, { props: { id: 7 } });
    expect(await screen.findByText("This note no longer exists.")).toBeTruthy();
  });

  it("autosaves 500 ms after typing stops, once, with sanitised html", async () => {
    const { editor } = await setup();
    vi.useFakeTimers();
    typeInto(editor, "<div>a</div>");
    await vi.advanceTimersByTimeAsync(300);
    typeInto(editor, '<div style="color:red" onclick="x">ab</div><script>evil()</script>');
    await vi.advanceTimersByTimeAsync(499);
    expect(api().saveNoteContent).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(api().saveNoteContent).toHaveBeenCalledTimes(1);
    expect(api().saveNoteContent).toHaveBeenCalledWith(7, "<div>ab</div>");
    await vi.advanceTimersByTimeAsync(2000);
    expect(api().saveNoteContent).toHaveBeenCalledTimes(1);
  });

  it("saves an emptied note as an empty string", async () => {
    const { editor } = await setup();
    vi.useFakeTimers();
    typeInto(editor, "<div><br></div>");
    await vi.advanceTimersByTimeAsync(500);
    expect(api().saveNoteContent).toHaveBeenCalledWith(7, "");
  });

  it("saves on blur without waiting", async () => {
    const { editor } = await setup();
    editor.focus();
    typeInto(editor, "<div>blurred</div>");
    fireEvent.focusOut(editor);
    await waitFor(() => expect(api().saveNoteContent).toHaveBeenCalledWith(7, "<div>blurred</div>"));
  });

  it("close flushes the pending save, then hides the note", async () => {
    const { user, editor } = await setup();
    typeInto(editor, "<div>last words</div>");
    await user.click(screen.getByRole("button", { name: "Close note" }));
    await waitFor(() => expect(api().closeNote).toHaveBeenCalledWith(7));
    expect(api().saveNoteContent).toHaveBeenCalledWith(7, "<div>last words</div>");
    expect(api().saveNoteContent.mock.invocationCallOrder[0]).toBeLessThan(api().closeNote.mock.invocationCallOrder[0]);
  });

  it("close does not save when nothing changed", async () => {
    const { user } = await setup();
    await user.click(screen.getByRole("button", { name: "Close note" }));
    await waitFor(() => expect(api().closeNote).toHaveBeenCalledWith(7));
    expect(api().saveNoteContent).not.toHaveBeenCalled();
  });

  it("+ creates a new open note in the same colour next to this one", async () => {
    const { user } = await setup({ color: "green" });
    await user.click(screen.getByRole("button", { name: "New note" }));
    expect(api().createNote).toHaveBeenCalledWith("green", true, 7);
  });

  it("changes the colour from the menu", async () => {
    const { user, container } = await setup();
    const sn = container.querySelector<HTMLElement>(".sn")!;
    expect(sn.dataset.color).toBe("purple");
    await user.click(screen.getByRole("button", { name: "Note menu" }));
    expect(screen.getByRole("menuitemradio", { name: "Purple" }).getAttribute("aria-checked")).toBe("true");
    await user.click(screen.getByRole("menuitemradio", { name: "Blue" }));
    expect(api().setNoteColor).toHaveBeenCalledWith(7, "blue");
    expect(sn.dataset.color).toBe("blue");
    expect(document.documentElement.style.getPropertyValue("--w-bar")).toBe("#86ADDB");
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("reverts the colour when saving it fails", async () => {
    const { user, container } = await setup();
    api().setNoteColor.mockRejectedValueOnce(new Error("nope"));
    await user.click(screen.getByRole("button", { name: "Note menu" }));
    await user.click(screen.getByRole("menuitemradio", { name: "Pink" }));
    await waitFor(() => expect(container.querySelector<HTMLElement>(".sn")!.dataset.color).toBe("purple"));
    expect(toast.current?.kind).toBe("error");
  });

  it("toggles always on top", async () => {
    const { user } = await setup();
    await user.click(screen.getByRole("button", { name: "Note menu" }));
    const item = screen.getByRole("menuitemcheckbox", { name: /Always on top/ });
    expect(item.getAttribute("aria-checked")).toBe("false");
    await user.click(item);
    expect(api().setNoteAlwaysOnTop).toHaveBeenCalledWith(7, true);
    await user.click(screen.getByRole("button", { name: "Note menu" }));
    expect(screen.getByRole("menuitemcheckbox", { name: /Always on top/ }).getAttribute("aria-checked")).toBe("true");
  });

  it("disables Convert selection to task when nothing is selected", async () => {
    const { user } = await setup();
    window.getSelection()!.removeAllRanges();
    await user.click(screen.getByRole("button", { name: "Note menu" }));
    expect((screen.getByRole("menuitem", { name: /Convert selection to task/ }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("converts the selected text into a task in the chosen section", async () => {
    const { user, editor } = await setup();
    editor.focus();
    selectText(editor, "Buy milk");
    await fireEvent.pointerDown(screen.getByRole("button", { name: "Note menu" }));
    await fireEvent.click(screen.getByRole("button", { name: "Note menu" }));
    const convert = screen.getByRole("menuitem", { name: /Convert selection to task/ }) as HTMLButtonElement;
    expect(convert.disabled).toBe(false);
    await user.click(convert);
    await user.click(screen.getByRole("menuitem", { name: "This week" }));
    expect(api().noteTextToTask).toHaveBeenCalledWith(7, "Buy milk", "weekly");
    await waitFor(() => expect(toast.current?.message).toBe("Task added"));
    expect(screen.getByText("Task added")).toBeTruthy();
  });

  it("opens the notes library and archives from the menu", async () => {
    const { user, editor } = await setup();
    await user.click(screen.getByRole("button", { name: "Note menu" }));
    await user.click(screen.getByRole("menuitem", { name: "Open notes library" }));
    expect(api().openMaster).toHaveBeenCalledWith("notes");
    typeInto(editor, "<div>keep me</div>");
    await user.click(screen.getByRole("button", { name: "Note menu" }));
    await user.click(screen.getByRole("menuitem", { name: "Archive note" }));
    await waitFor(() => expect(api().archiveNote).toHaveBeenCalledWith(7));
    expect(api().saveNoteContent).toHaveBeenCalledWith(7, "<div>keep me</div>");
  });

  it("closes the menu with Escape and returns focus to the menu key", async () => {
    const { user } = await setup();
    const key = screen.getByRole("button", { name: "Note menu" });
    await user.click(key);
    expect(screen.getByRole("menu", { name: "Note menu" })).toBeTruthy();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(key);
  });

  it("shows the format keys only while the note is focused", async () => {
    const { editor } = await setup();
    expect(screen.queryByRole("toolbar", { name: "Formatting" })).toBeNull();
    await fireEvent.focusIn(editor);
    const bar = screen.getByRole("toolbar", { name: "Formatting" });
    expect([...bar.querySelectorAll("button")].map((b) => b.getAttribute("aria-label"))).toEqual([
      "Bold (Ctrl+B)", "Italic (Ctrl+I)", "Underline (Ctrl+U)", "Strikethrough (Ctrl+Shift+X)", "Bullet list (Ctrl+Shift+8)", "Checklist (Ctrl+Shift+C)",
    ]);
    await fireEvent.focusOut(editor);
    expect(screen.queryByRole("toolbar")).toBeNull();
  });

  it("Ctrl+Shift+C makes a checklist; clicking the box ticks it and saves", async () => {
    const { editor } = await setup({ contentHtml: "<div>Milk</div>", contentText: "Milk" });
    editor.focus();
    const r = document.createRange();
    r.setStart(editor.querySelector("div")!.firstChild!, 2);
    r.collapse(true);
    window.getSelection()!.removeAllRanges();
    window.getSelection()!.addRange(r);
    await fireEvent.keyDown(editor, { key: "C", code: "KeyC", ctrlKey: true, shiftKey: true });
    expect(editor.innerHTML).toBe('<ul class="checklist"><li data-checked="false">Milk</li></ul>');
    const li = editor.querySelector("li")!;
    await fireEvent.mouseDown(li, { button: 0, clientX: 4 });
    expect(li.getAttribute("data-checked")).toBe("true");
    fireEvent.focusOut(editor);
    await waitFor(() => expect(api().saveNoteContent).toHaveBeenCalledWith(7, '<ul class="checklist"><li data-checked="true">Milk</li></ul>'));
  });

  it("pastes as plain text", async () => {
    const { editor } = await setup({ contentHtml: "<div>x</div>", contentText: "x" });
    editor.focus();
    const r = document.createRange();
    r.setStart(editor.querySelector("div")!.firstChild!, 1);
    r.collapse(true);
    window.getSelection()!.removeAllRanges();
    window.getSelection()!.addRange(r);
    const ev = new Event("paste", { bubbles: true, cancelable: true }) as ClipboardEvent;
    Object.defineProperty(ev, "clipboardData", { value: { getData: (t: string) => (t === "text/plain" ? "a\nb" : "<img src=x onerror=alert(1)>") } });
    editor.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(true);
    expect(editor.innerHTML).toBe("<div>xa<br>b</div>");
  });

  it("Ctrl+N opens a new note", async () => {
    const { editor } = await setup();
    await fireEvent.keyDown(editor, { key: "n", ctrlKey: true });
    expect(api().createNote).toHaveBeenCalledWith("purple", true, 7);
  });

  it("picks up colour and content changes made elsewhere, but not while editing", async () => {
    const { editor, container } = await setup();
    api().getNote.mockResolvedValue(noteFixture({ color: "yellow", alwaysOnTop: true, contentHtml: "<div>from the library</div>" }));
    editor.focus();
    await fireEvent.focusIn(editor);
    m.ref.handlers.forEach((h) => h({ revision: 2, scopes: ["notes"] }));
    await waitFor(() => expect(container.querySelector<HTMLElement>(".sn")!.dataset.color).toBe("yellow"));
    expect(editor.textContent).toContain("Buy milk today");
    await fireEvent.focusOut(editor);
    m.ref.handlers.forEach((h) => h({ revision: 3, scopes: ["notes"] }));
    await waitFor(() => expect(editor.innerHTML).toBe("<div>from the library</div>"));
    m.ref.handlers.forEach((h) => h({ revision: 4, scopes: ["tasks"] }));
    expect(api().getNote).toHaveBeenCalledTimes(3);
  });

  it("keeps unsaved text when a save fails and retries on the next flush", async () => {
    const { editor } = await setup();
    api().saveNoteContent.mockRejectedValueOnce(new Error("disk full"));
    typeInto(editor, "<div>v1</div>");
    fireEvent.focusOut(editor);
    await waitFor(() => expect(toast.current?.kind).toBe("error"));
    fireEvent.focusOut(editor);
    await waitFor(() => expect(api().saveNoteContent).toHaveBeenCalledTimes(2));
    expect(api().saveNoteContent).toHaveBeenLastCalledWith(7, "<div>v1</div>");
  });

  it("close and archive keep the window open when the last edits could not be saved", async () => {
    const { user, editor } = await setup();
    api().saveNoteContent.mockRejectedValue(new Error("disk full"));
    typeInto(editor, "<div>unsaved</div>");
    await user.click(screen.getByRole("button", { name: "Close note" }));
    await waitFor(() => expect(toast.current?.kind).toBe("error"));
    expect(api().closeNote).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Note menu" }));
    await user.click(await screen.findByRole("menuitem", { name: /Archive/ }));
    await waitFor(() => expect(api().saveNoteContent).toHaveBeenCalledTimes(2));
    expect(api().archiveNote).not.toHaveBeenCalled();
    expect(editor.innerHTML).toBe("<div>unsaved</div>");
  });

  it("ignores a reload that is older than the text it already has", async () => {
    const { editor } = await setup({ updatedAt: "2026-12-12T10:05:00Z" });
    api().getNote.mockResolvedValue(noteFixture({ contentHtml: "<div>old</div>", updatedAt: "2026-12-12T10:00:00Z" }));
    m.ref.handlers.forEach((h) => h({ revision: 2, scopes: ["notes"] }));
    await waitFor(() => expect(api().getNote).toHaveBeenCalledTimes(2));
    await new Promise((r) => setTimeout(r, 10));
    expect(editor.textContent).toContain("Buy milk today");
  });

  it("keeps the format keys while focus moves from the text to them", async () => {
    const { editor } = await setup();
    await fireEvent.focusIn(editor);
    const bold = screen.getByRole("button", { name: "Bold (Ctrl+B)" });
    await fireEvent.focusOut(editor, { relatedTarget: bold });
    expect(screen.getByRole("toolbar", { name: "Formatting" })).toBeTruthy();
    await fireEvent.focusOut(bold, { relatedTarget: document.body });
    expect(screen.queryByRole("toolbar")).toBeNull();
  });

  it("shows today's tasks above the text, in a section that can be collapsed and remembers it", async () => {
    const { user } = await setup();
    expect(await screen.findByText("Water the plants")).toBeTruthy();
    expect(screen.queryByRole("tab")).toBeNull();
    const toggle = screen.getByRole("button", { name: /^Tasks/ });
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    await user.click(toggle);
    expect(api().setNoteTasksOpen).toHaveBeenCalledWith(7, false);
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(document.getElementById(toggle.getAttribute("aria-controls")!)!.hidden).toBe(true);
  });

  it("opens collapsed when the note was left collapsed; a failed save reverts it", async () => {
    const { user } = await setup({ tasksOpen: false });
    const toggle = screen.getByRole("button", { name: /^Tasks/ });
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    api().setNoteTasksOpen.mockRejectedValueOnce(new Error("disk full"));
    await user.click(toggle);
    await waitFor(() => expect(toggle.getAttribute("aria-expanded")).toBe("false"));
    expect(toast.current?.kind).toBe("error");
  });

  it("the title bar and the menu open the dashboard", async () => {
    const { user, container } = await setup();
    const keys = [...container.querySelectorAll("header.sn-bar button")].map((b) => b.getAttribute("aria-label"));
    expect(keys).toEqual(["New note", "Open dashboard", "Note menu", "Close note"]);
    await user.click(screen.getByRole("button", { name: "Open dashboard" }));
    expect(api().openMaster).toHaveBeenLastCalledWith("overview");
    await user.click(screen.getByRole("button", { name: "Note menu" }));
    await user.click(screen.getByRole("menuitem", { name: "Open dashboard" }));
    expect(api().openMaster).toHaveBeenCalledTimes(2);
  });
});
