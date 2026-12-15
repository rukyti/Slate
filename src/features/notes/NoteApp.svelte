<!--
  One sticky note window (label `note-<id>`), laid out like the main sticky: a thin title bar in
  the note's colour (drag region; "+" new note, the dashboard key, "···" menu and "×" close, which
  hides the note and keeps it), Today's tasks in a collapsible section (TaskPanel, the same rows as
  the main sticky; expanded or not is remembered per note), then the note text (NoteText).
  Changes made elsewhere (colour, always on top, content while it is not being edited) arrive
  through `slate://changed` with the "notes" scope. Styles live in styles/notes.css.
-->
<script lang="ts">
  import "../../styles/widget.css";
  import "../../styles/notes.css";
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import type { Note, NoteColor, Section } from "../../types";
  import { api, ApiError, onChange } from "../../services/api";
  import { settings } from "../../stores/settings.svelte";
  import { setFormatPrefs } from "../../utils/format";
  import Toast from "../../components/Toast.svelte";
  import { toast } from "../../components/toasts.svelte";
  import PopupMenu from "../../components/menu/PopupMenu.svelte";
  import LineIcon from "../../components/LineIcon.svelte";
  import TaskPanel from "../widget/TaskPanel.svelte";
  import { applyNoteColor, applyStickyLook, watchColorScheme, watchContrast } from "../widget/theme";
  import NoteMenu from "./NoteMenu.svelte";
  import NoteText from "./NoteText.svelte";

  let { id }: { id: number } = $props();

  let note = $state<Note | null>(null);
  let loadError = $state<{ code: string; message: string } | null>(null);
  let text: NoteText | undefined = $state();
  let menuBtn: HTMLButtonElement | undefined = $state();
  let menu = $state<{ selection: string } | null>(null);
  let prefersDark = $state(false);
  let prefersMore = $state(false);

  $effect(() => {
    const s = settings.value;
    if (!s) return;
    applyStickyLook(s.appearance, prefersDark, prefersMore);
    setFormatPrefs({ time: s.general.timeFormat, date: s.general.dateFormat });
  });
  $effect(() => {
    applyNoteColor(note?.color);
  });
  $effect(() => {
    document.title = note?.title ? `${note.title} - Note` : "Note";
  });

  // ---- load ---------------------------------------------------------------------------------
  function errInfo(e: unknown) {
    return e instanceof ApiError ? { code: e.code, message: e.message } : { code: "unknown", message: message(e) };
  }
  function message(e: unknown) { return e instanceof Error ? e.message : String(e); }

  async function load() {
    try {
      note = await api.getNote(id);
      loadError = null;
    } catch (e) {
      loadError = errInfo(e);
    }
  }

  /** Picks up changes made elsewhere; NoteText leaves the text alone while it is in use. */
  async function refresh() {
    if (!note) return load();
    let n: Note;
    try { n = await api.getNote(id); } catch { return; }
    if (!note) return;
    Object.assign(note, n);
  }

  async function save(html: string) {
    const n = await api.saveNoteContent(id, html);
    if (n && note) { note.title = n.title; note.updatedAt = n.updatedAt; note.contentHtml = n.contentHtml; }
  }

  onMount(() => {
    let disposed = false;
    const cleanups: (() => void)[] = [];
    const keep = (un: () => void) => (disposed ? un() : cleanups.push(un));
    settings.start().catch(() => {});
    void load();
    onChange((e) => { if (e.scopes.includes("notes") || e.scopes.includes("data")) void refresh(); }).then(keep, () => {});
    // Alt+F4 / OS close: Rust asks us to save first, then we close ourselves.
    try {
      getCurrentWindow().listen("slate://note-close-requested", () => { void close(); }).then(keep, () => {});
    } catch { /* no Tauri runtime (tests) */ }
    cleanups.push(watchColorScheme((d) => (prefersDark = d)));
    cleanups.push(watchContrast((m) => (prefersMore = m)));
    return () => {
      disposed = true;
      cleanups.forEach((f) => f());
    };
  });

  // ---- title bar ----------------------------------------------------------------------------
  async function newNote() {
    try { await api.createNote(note?.color ?? null, true, id); } catch (e) { toast.error(message(e)); }
  }

  async function close() {
    menu = null;
    await text?.flush();
    try { await api.closeNote(id); } catch (e) { toast.error(message(e)); }
  }

  function toggleMenu() {
    if (menu) { menu = null; return; }
    menu = { selection: text?.selection() ?? "" };
  }

  function closeMenu(restoreFocus: boolean) {
    menu = null;
    if (restoreFocus) menuBtn?.focus();
  }

  async function setColor(c: NoteColor) {
    if (!note) return;
    menu = null;
    const prev = note.color;
    if (prev === c) return;
    note.color = c;
    try { await api.setNoteColor(id, c); } catch (e) { note.color = prev; toast.error(message(e)); }
  }

  async function toggleOnTop() {
    if (!note) return;
    menu = null;
    const next = !note.alwaysOnTop;
    note.alwaysOnTop = next;
    try { await api.setNoteAlwaysOnTop(id, next); } catch (e) { note.alwaysOnTop = !next; toast.error(message(e)); }
  }

  async function setTasksOpen(open: boolean) {
    if (!note) return;
    note.tasksOpen = open;
    try { await api.setNoteTasksOpen(id, open); } catch (e) { note.tasksOpen = !open; toast.error(message(e)); }
  }

  async function convert(section: Section) {
    const selected = menu?.selection ?? "";
    menu = null;
    if (!selected) return;
    try {
      await api.noteTextToTask(id, selected, section);
      toast.show("Task added", { ms: 2500 });
    } catch (e) { toast.error(message(e)); }
  }

  function openMaster(view: string) {
    menu = null;
    void api.openMaster(view).catch((e) => toast.error(message(e)));
  }

  async function archive() {
    menu = null;
    await text?.flush();
    try { await api.archiveNote(id); } catch (e) { toast.error(message(e)); }
  }

  function onWindowKey(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "n") {
      e.preventDefault();
      void newNote();
    }
  }

  function startResize(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    try { getCurrentWindow().startResizeDragging("SouthEast").catch(() => {}); } catch { /* not inside Tauri */ }
  }
</script>

<svelte:window onkeydown={onWindowKey} />

<div class="sn" data-color={note?.color ?? "purple"}>
  <header class="sn-bar" data-tauri-drag-region>
    <button type="button" class="sn-key" title="New note (Ctrl+N)" aria-label="New note" onclick={() => void newNote()}>
      <LineIcon name="plus" />
    </button>
    <span class="sn-drag" data-tauri-drag-region></span>
    {#if note?.alwaysOnTop}<span class="sn-pin" title="Always on top" data-tauri-drag-region aria-hidden="true"></span>{/if}
    <button type="button" class="sn-key" title="Open dashboard" aria-label="Open dashboard" onclick={() => openMaster("overview")}>
      <LineIcon name="dashboard" size={11} />
    </button>
    <button
      type="button" class="sn-key" title="Menu" aria-label="Note menu" aria-haspopup="menu" aria-expanded={!!menu}
      bind:this={menuBtn} onpointerdown={() => text?.captureSelection()} onclick={toggleMenu}
    >
      <LineIcon name="more" />
    </button>
    <button type="button" class="sn-key" title="Close (the note is kept)" aria-label="Close note" onclick={() => void close()}>
      <LineIcon name="close" />
    </button>
  </header>

  {#if loadError && !note}
    <div class="sn-state" role="alert">
      <p>{loadError.code === "not_found" ? "This note no longer exists." : `Couldn't open this note: ${loadError.message}`}</p>
      <button type="button" class="sn-btn" onclick={() => void load()}>Try again</button>
    </div>
  {:else}
    {#if note}
      <TaskPanel open={note.tasksOpen} ontoggle={(o) => void setTasksOpen(o)} />
    {/if}
    <NoteText bind:this={text} html={note?.contentHtml ?? null} {save} />
  {/if}

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="sn-grip" title="Drag to resize" aria-hidden="true" onpointerdown={startResize}><LineIcon name="resize" size={10} /></div>

  {#if menu && note}
    <NoteMenu
      color={note.color}
      alwaysOnTop={note.alwaysOnTop}
      selection={menu.selection}
      onclose={closeMenu}
      oncolor={(c) => void setColor(c)}
      ontop={() => void toggleOnTop()}
      onconvert={(s) => void convert(s)}
      ondashboard={() => openMaster("overview")}
      onlibrary={() => openMaster("notes")}
      onarchive={() => void archive()}
    />
  {/if}
  <Toast />
  <PopupMenu />
</div>
