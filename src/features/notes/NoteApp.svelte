<!--
  One sticky note window (label `note-<id>`). A thin title bar in the note's accent colour is the
  drag region and holds "+" (new note), "···" (menu) and "×" (close: hides the note, keeps it).
  The body is a contenteditable editor on dark charcoal. Content is sanitised (sanitize.ts)
  before it is rendered and before it is saved; autosave runs 500 ms after typing stops and
  again on blur, close and unload. Changes made elsewhere (colour, always on top, content while
  the note is not being edited) arrive through `slate://changed` with the "notes" scope.
  Styles live in styles/notes.css.
-->
<script lang="ts">
  import "../../styles/notes.css";
  import { onMount, tick } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import type { Note, NoteColor, Section } from "../../types";
  import { api, ApiError, onChange } from "../../services/api";
  import { settings } from "../../stores/settings.svelte";
  import PixelIcon from "../../components/PixelIcon.svelte";
  import Toast from "../../components/Toast.svelte";
  import { toast } from "../../components/toast.svelte";
  import NoteMenu from "./NoteMenu.svelte";
  import { swatchFor } from "./colors";
  import { sanitizeNoteHtml } from "./sanitize";
  import {
    closestAtCaret, exec, exitEmptyItem, insertPlainText, isEmptyNote, normalizeChecklists, queryState,
    selectedTextIn, toggleBullets, toggleChecked, toggleChecklist, type InlineFormat,
  } from "./editor";

  let { id }: { id: number } = $props();

  const SAVE_DEBOUNCE_MS = 500;
  /** Width of the checkbox area at the start of a checklist item (matches notes.css). */
  const CHECK_HIT_PX = 20;

  let note = $state<Note | null>(null);
  let loadError = $state<{ code: string; message: string } | null>(null);
  let editor: HTMLDivElement | undefined = $state();
  let menuBtn: HTMLButtonElement | undefined = $state();
  let focused = $state(false);
  let empty = $state(true);
  let menu = $state<{ selection: string } | null>(null);
  let active = $state({ bold: false, italic: false, underline: false, strikeThrough: false, bullets: false, checklist: false });

  const swatch = $derived(swatchFor(note?.color));

  $effect(() => {
    const fs = settings.value?.appearance.fontSize;
    if (fs) document.documentElement.dataset.fontSize = fs;
  });
  $effect(() => {
    document.title = note?.title ? `${note.title} - Note` : "Note";
  });

  // ---- load / render ------------------------------------------------------------------------
  function errInfo(e: unknown) {
    return e instanceof ApiError ? { code: e.code, message: e.message } : { code: "unknown", message: message(e) };
  }
  function message(e: unknown) { return e instanceof Error ? e.message : String(e); }

  /** Last content known to be stored (what the editor held at the last successful save). */
  let lastSaved = "";
  let dirty = false;
  let saveTimer: ReturnType<typeof setTimeout> | null = null;
  let saving: Promise<void> = Promise.resolve();
  /** Text selected in the editor (kept while focus moves to the menu button). */
  let lastSelection = "";

  function render(html: string) {
    if (!editor) return;
    editor.innerHTML = sanitizeNoteHtml(html);
    normalizeChecklists(editor);
    empty = isEmptyNote(editor);
    lastSaved = currentHtml();
  }

  function currentHtml(): string {
    if (!editor || isEmptyNote(editor)) return "";
    return sanitizeNoteHtml(editor.innerHTML);
  }

  async function load() {
    try {
      const n = await api.getNote(id);
      note = n;
      loadError = null;
      await tick();
      render(n.contentHtml);
    } catch (e) {
      loadError = errInfo(e);
    }
  }

  /** Picks up changes made elsewhere without touching the editor while it is in use. */
  async function refresh() {
    if (!note) return load();
    let n: Note;
    try { n = await api.getNote(id); } catch { return; }
    if (!note) return;
    note.color = n.color;
    note.alwaysOnTop = n.alwaysOnTop;
    note.title = n.title;
    note.updatedAt = n.updatedAt;
    note.archived = n.archived;
    if (focused || dirty || saveTimer) return;
    const incoming = sanitizeNoteHtml(n.contentHtml);
    if (incoming !== lastSaved && incoming !== currentHtml()) render(incoming);
  }

  // ---- autosave -----------------------------------------------------------------------------
  function changed() {
    if (!editor) return;
    normalizeChecklists(editor);
    empty = isEmptyNote(editor);
    dirty = true;
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(() => { saveTimer = null; void flush(); }, SAVE_DEBOUNCE_MS);
  }

  /** Saves now if there are unsaved edits. Resolves once every pending save has finished. */
  function flush(): Promise<void> {
    if (saveTimer) { clearTimeout(saveTimer); saveTimer = null; }
    if (!dirty || !editor || !note) return saving;
    dirty = false;
    const html = currentHtml();
    if (html === lastSaved) return saving;
    const before = lastSaved;
    lastSaved = html;
    saving = saving.then(async () => {
      try {
        const n = await api.saveNoteContent(id, html);
        if (n && note) { note.title = n.title; note.updatedAt = n.updatedAt; }
      } catch (e) {
        if (lastSaved === html) lastSaved = before;
        dirty = true;
        toast.error(`Couldn't save the note: ${message(e)}`);
      }
    });
    return saving;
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
    const onUnload = () => { void flush(); };
    const onHide = () => { if (document.visibilityState === "hidden") void flush(); };
    const onSelection = () => { if (editor && document.activeElement === editor) { lastSelection = selectedTextIn(editor); updateActive(); } };
    window.addEventListener("beforeunload", onUnload);
    document.addEventListener("visibilitychange", onHide);
    document.addEventListener("selectionchange", onSelection);
    cleanups.push(
      () => window.removeEventListener("beforeunload", onUnload),
      () => document.removeEventListener("visibilitychange", onHide),
      () => document.removeEventListener("selectionchange", onSelection),
    );
    return () => {
      disposed = true;
      cleanups.forEach((f) => f());
      void flush();
    };
  });

  // ---- title bar ----------------------------------------------------------------------------
  async function newNote() {
    try { await api.createNote(note?.color ?? null, true, id); } catch (e) { toast.error(message(e)); }
  }

  async function close() {
    menu = null;
    await flush();
    try { await api.closeNote(id); } catch (e) { toast.error(message(e)); }
  }

  function captureSelection() {
    if (editor) lastSelection = selectedTextIn(editor) || (document.activeElement === editor ? "" : lastSelection);
  }

  function toggleMenu() {
    if (menu) { menu = null; return; }
    const now = editor ? selectedTextIn(editor) : "";
    menu = { selection: now || lastSelection };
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

  async function convert(section: Section) {
    const text = menu?.selection ?? "";
    menu = null;
    if (!text) return;
    try {
      await api.noteTextToTask(id, text, section);
      toast.show("Task added", { ms: 2500 });
    } catch (e) { toast.error(message(e)); }
  }

  function openLibrary() {
    menu = null;
    void api.openMaster("notes").catch((e) => toast.error(message(e)));
  }

  async function archive() {
    menu = null;
    await flush();
    try { await api.archiveNote(id); } catch (e) { toast.error(message(e)); }
  }

  // ---- editor -------------------------------------------------------------------------------
  function updateActive() {
    if (!editor) return;
    const list = closestAtCaret<HTMLElement>(editor, "ul, ol");
    active = {
      bold: queryState("bold"), italic: queryState("italic"), underline: queryState("underline"),
      strikeThrough: queryState("strikeThrough"),
      bullets: !!list && !list.matches(".checklist"), checklist: !!list?.matches(".checklist"),
    };
  }

  function format(kind: InlineFormat | "bullets" | "checklist") {
    if (!editor) return;
    if (document.activeElement !== editor) editor.focus();
    if (kind === "bullets") toggleBullets(editor);
    else if (kind === "checklist") toggleChecklist(editor);
    else exec(kind);
    changed();
    updateActive();
  }

  function onKeydown(e: KeyboardEvent) {
    if (!editor) return;
    const mod = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();
    if (mod && !e.shiftKey && !e.altKey) {
      const k = ({ b: "bold", i: "italic", u: "underline" } as const)[key as "b" | "i" | "u"];
      if (k) { e.preventDefault(); format(k); return; }
      if (key === "n") { e.preventDefault(); void newNote(); return; }
      if (key === "enter") {
        const li = closestAtCaret<HTMLElement>(editor, "ul.checklist > li");
        if (li) { e.preventDefault(); toggleChecked(li); changed(); }
        return;
      }
    }
    if (mod && e.shiftKey && !e.altKey) {
      if (e.code === "KeyX" || key === "x") { e.preventDefault(); format("strikeThrough"); return; }
      if (e.code === "Digit8" || key === "*" || key === "8") { e.preventDefault(); format("bullets"); return; }
      if (e.code === "KeyC" || key === "c") { e.preventDefault(); format("checklist"); return; }
    }
    if (e.key === "Enter" && !mod && !e.shiftKey && !e.altKey && exitEmptyItem(editor)) {
      e.preventDefault();
      changed();
      updateActive();
    }
  }

  function onInput(e: Event) {
    if (!editor) return;
    if ((e as InputEvent).inputType === "insertParagraph") {
      // A new checklist item copies its neighbour's attributes; it always starts unticked.
      const li = closestAtCaret<HTMLElement>(editor, "ul.checklist > li");
      if (li) li.setAttribute("data-checked", "false");
    }
    changed();
  }

  function onPaste(e: ClipboardEvent) {
    if (!editor) return;
    e.preventDefault();
    const text = e.clipboardData?.getData("text/plain") ?? "";
    if (!text) return;
    insertPlainText(editor, text);
    changed();
  }

  function onDrop(e: DragEvent) {
    // Dropped content would bring its own markup; only plain text is let in, via paste.
    e.preventDefault();
  }

  function onMousedown(e: MouseEvent) {
    if (e.button !== 0 || !editor) return;
    const li = (e.target as Element | null)?.closest?.("ul.checklist > li");
    if (!li || !editor.contains(li)) return;
    const x = e.clientX - li.getBoundingClientRect().left;
    if (x > CHECK_HIT_PX) return;
    e.preventDefault();
    toggleChecked(li);
    changed();
  }

  function onFocusIn() { focused = true; updateActive(); }
  function onFocusOut() { focused = false; void flush(); }

  function startResize(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    try { getCurrentWindow().startResizeDragging("SouthEast").catch(() => {}); } catch { /* not inside Tauri */ }
  }

  const KEYS: { kind: InlineFormat | "bullets" | "checklist"; glyph: string; label: string; cls: string }[] = [
    { kind: "bold", glyph: "B", label: "Bold (Ctrl+B)", cls: "k-b" },
    { kind: "italic", glyph: "I", label: "Italic (Ctrl+I)", cls: "k-i" },
    { kind: "underline", glyph: "U", label: "Underline (Ctrl+U)", cls: "k-u" },
    { kind: "strikeThrough", glyph: "S", label: "Strikethrough (Ctrl+Shift+X)", cls: "k-s" },
    { kind: "bullets", glyph: "•", label: "Bullet list (Ctrl+Shift+8)", cls: "k-ul" },
    { kind: "checklist", glyph: "", label: "Checklist (Ctrl+Shift+C)", cls: "k-cl" },
  ];
</script>

<div class="sn" style:--sn-bar={swatch.bar} style:--sn-bar-fg={swatch.fg} data-color={note?.color ?? "purple"}>
  <header class="sn-bar" data-tauri-drag-region>
    <button type="button" class="sn-key" title="New note (Ctrl+N)" aria-label="New note" onclick={() => void newNote()}>
      <PixelIcon name="plus" />
    </button>
    <span class="sn-drag" data-tauri-drag-region></span>
    {#if note?.alwaysOnTop}<span class="sn-pin" title="Always on top" data-tauri-drag-region aria-hidden="true"></span>{/if}
    <button
      type="button" class="sn-key" title="Menu" aria-label="Note menu" aria-haspopup="menu" aria-expanded={!!menu}
      bind:this={menuBtn} onpointerdown={captureSelection} onclick={toggleMenu}
    >
      <PixelIcon name="more" />
    </button>
    <button type="button" class="sn-key" title="Close (the note is kept)" aria-label="Close note" onclick={() => void close()}>
      <PixelIcon name="close" />
    </button>
  </header>

  {#if loadError && !note}
    <div class="sn-state" role="alert">
      <p>{loadError.code === "not_found" ? "This note no longer exists." : `Couldn't open this note: ${loadError.message}`}</p>
      <button type="button" class="sn-btn" onclick={() => void load()}>Try again</button>
    </div>
  {:else}
    <div class="sn-scroll">
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="sn-editor" class:empty
        bind:this={editor}
        contenteditable={note ? "true" : "false"}
        role="textbox" aria-multiline="true" aria-label="Note text" tabindex="0"
        data-placeholder="Take a note…"
        spellcheck="true"
        onkeydown={onKeydown}
        oninput={onInput}
        onpaste={onPaste}
        ondrop={onDrop}
        onmousedown={onMousedown}
        onfocusin={onFocusIn}
        onfocusout={onFocusOut}
        onkeyup={updateActive}
        onmouseup={updateActive}
      ></div>
    </div>
    {#if focused}
      <div class="sn-format" role="toolbar" aria-label="Formatting">
        {#each KEYS as k (k.kind)}
          <button
            type="button" class="sn-fkey {k.cls}" title={k.label} aria-label={k.label} aria-pressed={active[k.kind]}
            onmousedown={(e) => e.preventDefault()} onclick={() => format(k.kind)}
          >{k.glyph}</button>
        {/each}
      </div>
    {/if}
  {/if}

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="sn-grip" title="Drag to resize" aria-hidden="true" onpointerdown={startResize}><PixelIcon name="resize" /></div>

  {#if menu && note}
    <NoteMenu
      color={note.color}
      alwaysOnTop={note.alwaysOnTop}
      selection={menu.selection}
      onclose={closeMenu}
      oncolor={(c) => void setColor(c)}
      ontop={() => void toggleOnTop()}
      onconvert={(s) => void convert(s)}
      onlibrary={openLibrary}
      onarchive={() => void archive()}
    />
  {/if}
  <Toast />
</div>
