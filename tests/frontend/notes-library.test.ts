import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";

const changeHandlers = vi.hoisted(() => [] as ((e: { revision: number; scopes: string[] }) => void)[]);
vi.mock("../../src/services/api", async () => {
  const f = await import("./master-fixtures");
  return {
    api: f.makeApiMock(),
    onChange: vi.fn(async (h: (e: { revision: number; scopes: string[] }) => void) => { changeHandlers.push(h); return () => {}; }),
    ApiError: class extends Error {}, NAVIGATE_EVENT: "slate://navigate", CHANGE_EVENT: "slate://changed",
  };
});

import { api } from "../../src/services/api";
import NotesLibrary from "../../src/features/notes-library/NotesLibrary.svelte";
import { NOTE_SWATCH, notePreview, noteTitle, notesQuery, noteUpdated } from "../../src/features/notes-library/notes";
import { nav } from "../../src/features/dashboard/nav.svelte";
import { makeApiMock, note, notesFixture } from "./master-fixtures";

const m = api as unknown as ReturnType<typeof makeApiMock>;

describe("notes library helpers", () => {
  it("titles, previews, queries and swatches", () => {
    expect(noteTitle(note(1, { title: "" }))).toBe("Untitled note");
    expect(noteTitle(note(1, { title: "Ideas" }))).toBe("Ideas");
    expect(notePreview(note(1, { title: "Ideas", contentText: "\nIdeas\n\nOne\n  Two  \n" }))).toBe("One\nTwo");
    expect(notePreview(note(1, { title: "", contentText: "" }))).toBe("");
    expect(notesQuery("  milk ", true)).toEqual({ search: "milk", archived: true });
    expect(notesQuery("   ", false)).toEqual({ search: null, archived: false });
    expect(Object.keys(NOTE_SWATCH).sort()).toEqual(["blue", "green", "grey", "pink", "purple", "yellow"]);
    const now = new Date(2026, 11, 12, 15, 0);
    expect(noteUpdated(new Date(2026, 11, 12, 9, 5).toISOString(), now)).toMatch(/9|09/);
    expect(noteUpdated(new Date(2025, 0, 3).toISOString(), now)).toMatch(/2025/);
  });
});

describe("NotesLibrary view", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    changeHandlers.length = 0;
    nav.notesTab = "active";
    m.listNotes.mockImplementation(async () => notesFixture());
  });
  afterEach(() => cleanup());

  it("renders the active notes with colour, preview, state and count", async () => {
    render(NotesLibrary);
    expect(screen.getByRole("heading", { name: "Notes" })).toBeTruthy();
    const row = (await screen.findByText("Shopping list")).closest("li") as HTMLElement;
    expect(m.listNotes).toHaveBeenCalledWith({ search: null, archived: false });
    expect(within(row).getByText(/Milk\s+Eggs/)).toBeTruthy();
    expect(within(row).getByText("On desktop")).toBeTruthy();
    expect((row.querySelector(".nl-chip") as HTMLElement).style.background).not.toBe("");
    expect(screen.getByText("Untitled note")).toBeTruthy();
    expect(screen.getByText("2").closest(".nl-caption")?.textContent).toMatch(/2 notes · 1 on desktop/);
    expect(screen.getByRole("tab", { name: "Active" }).getAttribute("aria-selected")).toBe("true");
  });

  it("shows an empty state", async () => {
    m.listNotes.mockResolvedValue([]);
    render(NotesLibrary);
    expect(await screen.findByText(/No notes yet/)).toBeTruthy();
  });

  it("searches with a debounce", async () => {
    render(NotesLibrary);
    await screen.findByText("Shopping list");
    m.listNotes.mockResolvedValue([]);
    await fireEvent.input(screen.getByPlaceholderText("Search notes"), { target: { value: "milk" } });
    await waitFor(() => expect(m.listNotes).toHaveBeenLastCalledWith({ search: "milk", archived: false }));
    expect(await screen.findByText("No notes match your search.")).toBeTruthy();
  });

  it("creates, opens and archives notes", async () => {
    render(NotesLibrary);
    const row = (await screen.findByText("Shopping list")).closest("li") as HTMLElement;
    await fireEvent.click(screen.getByRole("button", { name: /New note/ }));
    expect(m.createNote).toHaveBeenCalledWith(null, true);

    await fireEvent.click(within(row).getByRole("button", { name: "Open Shopping list on desktop" }));
    expect(m.openNote).toHaveBeenCalledWith(1);
    // Clicking the row itself also opens the note.
    m.openNote.mockClear();
    await fireEvent.click(row);
    expect(m.openNote).toHaveBeenCalledWith(1);
    expect(m.openNote).toHaveBeenCalledTimes(1);

    await fireEvent.click(within(row).getByRole("button", { name: "Archive Shopping list" }));
    expect(m.archiveNote).toHaveBeenCalledWith(1);
    expect(m.openNote).toHaveBeenCalledTimes(1);

    await fireEvent.click(within(row).getByRole("button", { name: "Delete Shopping list" }));
    await fireEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Delete forever" }));
    await waitFor(() => expect(m.deleteNote).toHaveBeenCalledWith(1));
    expect(m.openNote).toHaveBeenCalledTimes(1);
  });

  it("restores and deletes archived notes after a confirm", async () => {
    nav.notesTab = "archive";
    m.listNotes.mockImplementation(async (q) => (q.archived ? [note(3, { title: "Old idea", archived: true, archivedAt: "2026-12-01T10:00:00Z" })] : []));
    render(NotesLibrary);
    const row = (await screen.findByText("Old idea")).closest("li") as HTMLElement;
    expect(m.listNotes).toHaveBeenCalledWith({ search: null, archived: true });
    expect(within(row).queryByRole("button", { name: /Archive/ })).toBeNull();

    await fireEvent.click(within(row).getByRole("button", { name: "Restore Old idea" }));
    expect(m.restoreNote).toHaveBeenCalledWith(3);

    await fireEvent.click(within(row).getByRole("button", { name: "Delete Old idea forever" }));
    const dlg = await screen.findByRole("alertdialog", { name: "Delete note forever?" });
    expect(m.deleteNote).not.toHaveBeenCalled();
    await fireEvent.click(within(dlg).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(m.deleteNote).not.toHaveBeenCalled();

    await fireEvent.click(within(row).getByRole("button", { name: "Delete Old idea forever" }));
    await fireEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Delete forever" }));
    await waitFor(() => expect(m.deleteNote).toHaveBeenCalledWith(3));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    // Rows in the archive do not open on click.
    await fireEvent.click(row);
    expect(m.openNote).not.toHaveBeenCalled();
  });

  it("switches tabs and refreshes on notes changes", async () => {
    render(NotesLibrary);
    await screen.findByText("Shopping list");
    await fireEvent.click(screen.getByRole("tab", { name: "Archive" }));
    await waitFor(() => expect(m.listNotes).toHaveBeenLastCalledWith({ search: null, archived: true }));
    expect(nav.notesTab).toBe("archive");

    await waitFor(() => expect(changeHandlers.length).toBe(1));
    const calls = m.listNotes.mock.calls.length;
    changeHandlers[0]({ revision: 2, scopes: ["tasks"] });
    expect(m.listNotes.mock.calls.length).toBe(calls);
    changeHandlers[0]({ revision: 3, scopes: ["notes"] });
    await waitFor(() => expect(m.listNotes.mock.calls.length).toBe(calls + 1));
  });
});
