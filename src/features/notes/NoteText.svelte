<!--
  Contenteditable note text. Autosaves 500 ms after typing stops, and on blur/hide/unload.
  New `html` is only applied while not editing, so remote changes never clobber typing.
-->
<script lang="ts">
  import "../../styles/notes.css";
  import { onMount, untrack } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { toast } from "../../components/toasts.svelte";
  import { sanitizeNoteHtml } from "./sanitize";
  import {
    closestAtCaret, exec, exitEmptyItem, insertPlainText, isEmptyNote, normalizeChecklists, queryState,
    selectedTextIn, toggleBullets, toggleChecked, toggleChecklist, type InlineFormat,
  } from "./editor";

  let { html, noteId = null, save, label = "Note text", placeholder = "Take a note…" }: {
    html: string | null;
    /** The note being edited; when it changes, pending edits are dropped and `html` is shown. */
    noteId?: number | null;
    /** Stores sanitised html ("" for an empty note) in note `id`; rejects when the save failed. */
    save: (html: string, id: number | null) => Promise<void>;
    label?: string;
    placeholder?: string;
  } = $props();

  const SAVE_DEBOUNCE_MS = 500;
  /** Sent by the shell before Slate quits. */
  const FLUSH_EVENT = "slate://flush-notes";
  /** Width of the checkbox area at the start of a checklist item (matches notes.css). */
  const CHECK_HIT_PX = 20;

  let root: HTMLDivElement | undefined = $state();
  let editor: HTMLDivElement | undefined = $state();
  let focused = $state(false);
  let empty = $state(true);
  let active = $state({ bold: false, italic: false, underline: false, strikeThrough: false, bullets: false, checklist: false });

  /** Last content known to be stored (what the editor held at the last successful save). */
  let lastSaved = "";
  let rendered = false;
  let dirty = false;
  let saveTimer: ReturnType<typeof setTimeout> | null = null;
  let saving: Promise<boolean> = Promise.resolve(true);
  /** Note the editor content belongs to. */
  let boundId: number | null = null;
  let inFlight = 0;
  /** Text selected in the editor (kept while focus moves to a menu). */
  let lastSelection = "";

  $effect(() => {
    const incoming = html;
    const id = noteId;
    untrack(() => sync(incoming, id));
  });

  function sync(raw: string | null, id = noteId) {
    if (raw == null || !editor) return;
    if (id !== boundId) {
      // A note created by our own save keeps its text; a switch to another note starts fresh.
      const switched = boundId != null;
      boundId = id;
      if (switched) {
        if (saveTimer) { clearTimeout(saveTimer); saveTimer = null; }
        dirty = false;
        rendered = true;
        render(raw);
        return;
      }
    }
    if (!rendered) { rendered = true; render(raw); return; }
    if (focused || dirty || saveTimer || inFlight) return;
    const clean = sanitizeNoteHtml(raw);
    if (clean !== lastSaved && clean !== currentHtml()) render(clean);
  }

  function render(raw: string) {
    if (!editor) return;
    editor.innerHTML = sanitizeNoteHtml(raw);
    normalizeChecklists(editor);
    empty = isEmptyNote(editor);
    lastSaved = currentHtml();
  }

  function currentHtml(): string {
    if (!editor || isEmptyNote(editor)) return "";
    return sanitizeNoteHtml(editor.innerHTML);
  }

  function message(e: unknown) { return e instanceof Error ? e.message : String(e); }

  // ---- autosave -----------------------------------------------------------------------------
  function changed() {
    if (!editor) return;
    normalizeChecklists(editor);
    empty = isEmptyNote(editor);
    dirty = true;
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(() => { saveTimer = null; void flush(); }, SAVE_DEBOUNCE_MS);
  }

  /** Saves now if there are unsaved edits. Resolves once every pending save has finished: false when the last one failed. */
  export function flush(): Promise<boolean> {
    if (saveTimer) { clearTimeout(saveTimer); saveTimer = null; }
    if (!dirty || !editor || !rendered) return saving;
    dirty = false;
    const next = currentHtml();
    if (next === lastSaved) return saving;
    const before = lastSaved;
    const id = boundId;
    lastSaved = next;
    inFlight++;
    saving = saving.then(async () => {
      try {
        await save(next, id);
        return true;
      } catch (e) {
        if (boundId === id) {
          if (lastSaved === next) lastSaved = before;
          dirty = true;
        }
        toast.error(`Couldn't save the note: ${message(e)}`);
        return false;
      } finally {
        inFlight--;
      }
    });
    return saving;
  }

  /** Text selected now, else the last selection made in the editor. */
  export function selection(): string {
    return (editor ? selectedTextIn(editor) : "") || lastSelection;
  }

  /** Remembers the current selection before focus moves away (e.g. to a menu key). */
  export function captureSelection() {
    if (editor) lastSelection = selectedTextIn(editor) || (document.activeElement === editor ? "" : lastSelection);
  }

  onMount(() => {
    const onUnload = () => { void flush(); };
    const onHide = () => { if (document.visibilityState === "hidden") void flush(); };
    const onSelection = () => { if (editor && document.activeElement === editor) { lastSelection = selectedTextIn(editor); updateActive(); } };
    window.addEventListener("beforeunload", onUnload);
    document.addEventListener("visibilitychange", onHide);
    document.addEventListener("selectionchange", onSelection);
    let unlisten: (() => void) | null = null;
    let disposed = false;
    try {
      listen(FLUSH_EVENT, () => { void flush(); }).then((un) => (disposed ? un() : (unlisten = un)), () => {});
    } catch { /* not inside Tauri */ }
    return () => {
      disposed = true;
      unlisten?.();
      window.removeEventListener("beforeunload", onUnload);
      document.removeEventListener("visibilitychange", onHide);
      document.removeEventListener("selectionchange", onSelection);
      void flush();
    };
  });

  // ---- editing ------------------------------------------------------------------------------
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
  function onFocusOut(e: FocusEvent) {
    // Moving between the text and its format keys keeps the keys up.
    if (e.relatedTarget instanceof Node && root?.contains(e.relatedTarget)) return;
    focused = false;
    if (dirty || saveTimer || inFlight) void flush();
    // Nothing of ours pending: show what arrived from elsewhere while the text had focus.
    else sync(html);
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

<div class="sn-text" bind:this={root} onfocusin={onFocusIn} onfocusout={onFocusOut}>
  <div class="sn-scroll">
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="sn-editor" class:empty
      bind:this={editor}
      contenteditable={html != null ? "true" : "false"}
      role="textbox" aria-multiline="true" aria-label={label} tabindex="0"
      data-placeholder={placeholder}
      spellcheck="true"
      onkeydown={onKeydown}
      oninput={onInput}
      onpaste={onPaste}
      ondrop={onDrop}
      onmousedown={onMousedown}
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
</div>
