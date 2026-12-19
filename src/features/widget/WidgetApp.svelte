<!--
  The main sticky: title bar, task section (TaskPanel), then free text kept in an ordinary
  note created on first write.
-->
<script lang="ts">
  import "../../styles/widget.css";
  import "../../styles/notes.css";
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
  import type { Note, Section, WidgetSize } from "../../types";
  import { api, FOCUS_ADD_EVENT, onChange } from "../../services/api";
  import { settings } from "../../stores/settings.svelte";
  import { setFormatPrefs } from "../../utils/format";
  import LineIcon from "../../components/LineIcon.svelte";
  import Toast from "../../components/Toast.svelte";
  import { toast } from "../../components/toasts.svelte";
  import PopupMenu from "../../components/menu/PopupMenu.svelte";
  import { showMenu, type MenuEntry } from "../../components/menu/menu.svelte";
  import NoteText from "../notes/NoteText.svelte";
  import WidgetHeader from "./WidgetHeader.svelte";
  import TaskPanel from "./TaskPanel.svelte";
  import { applyAppearance, watchColorScheme, watchContrast } from "./theme";
  import { shouldApplySize, windowSizeFor } from "./size";

  let prefersDark = $state(false);
  let prefersMore = $state(false);
  let panel: TaskPanel | undefined = $state();
  /** Stored text of the sticky (null until loaded) and its note (null until one exists). */
  let noteHtml = $state<string | null>(null);
  let noteId = $state<number | null>(null);
  /** updatedAt of the text last shown or saved; older loads are ignored. */
  let noteAt = "";
  let loads = 0;

  const s = $derived(settings.value);
  const locked = $derived(s?.widget.locked ?? false);
  const showCompleted = $derived(s?.appearance.showCompleted ?? true);
  const tasksOpen = $derived(s?.widget.tasksOpen ?? true);
  const drag = $derived(locked ? undefined : "");

  $effect(() => {
    if (!s) return;
    applyAppearance(s.appearance, prefersDark, prefersMore);
    setFormatPrefs({ time: s.general.timeFormat, date: s.general.dateFormat });
  });

  // S / M / L presets: resize the window only when the preset actually changes (on first load
  // only when the window does not remember its own dimensions).
  let appliedSize: WidgetSize | null = null;
  $effect(() => {
    if (!s) return;
    const next = s.widget.size ?? "medium";
    document.documentElement.dataset.widgetSize = next;
    const apply = shouldApplySize(appliedSize, next, s.widget.rememberDimensions);
    appliedSize = next;
    if (!apply) return;
    const { w, h } = windowSizeFor(next);
    try { getCurrentWindow().setSize(new LogicalSize(w, h)).catch(() => {}); } catch { /* not inside Tauri */ }
  });

  function message(e: unknown) { return e instanceof Error ? e.message : String(e); }

  function showNote(n: Note | null) {
    noteId = n?.id ?? null;
    noteAt = n?.updatedAt ?? "";
    noteHtml = n?.contentHtml ?? "";
  }

  async function loadNote() {
    const req = ++loads;
    try {
      const n = await api.getWidgetNote();
      if (req !== loads || (n && n.id === noteId && n.updatedAt < noteAt)) return;
      showNote(n);
    } catch {
      // Saving still works: the store finds or creates the note itself.
      if (req === loads) noteHtml ??= "";
    }
  }

  /** Saves into the note the text was written in; the first save creates the sticky's note. */
  async function saveNote(html: string, id: number | null) {
    if (!html && id == null) return;
    const n = id == null ? await api.saveWidgetNote(html) : await api.saveNoteContent(id, html);
    if (id === noteId && n.updatedAt >= noteAt) showNote(n);
  }

  onMount(() => {
    let disposed = false;
    const cleanups: (() => void)[] = [];
    const keep = (un: () => void) => (disposed ? un() : cleanups.push(un));
    settings.start().catch(() => {});
    void loadNote();
    onChange((e) => { if (e.scopes.includes("notes") || e.scopes.includes("data")) void loadNote(); }).then(keep, () => {});
    try {
      listen<{ section?: Section } | null>(FOCUS_ADD_EVENT, (ev) => panel?.openAdd(ev.payload?.section ?? undefined)).then(keep, () => {});
    } catch { /* not running inside Tauri */ }
    cleanups.push(watchColorScheme((d) => (prefersDark = d)));
    cleanups.push(watchContrast((m) => (prefersMore = m)));
    return () => {
      disposed = true;
      cleanups.forEach((f) => f());
    };
  });

  function fail(e: unknown) {
    toast.error(message(e));
  }

  function switchToDashboard() {
    void api.switchToDashboard("overview").catch(fail);
  }

  function minimise() {
    void api.minimizeWidget().catch(fail);
  }

  /** Close = hide the sticky (Slate keeps running in the tray), same as "Hide widget". */
  function hide() {
    void api.setWidgetVisible(false).catch(fail);
  }

  async function updateSettings(fn: Parameters<typeof settings.update>[0]) {
    try { await settings.update(fn); } catch (e) { toast.error(message(e)); }
  }

  function setTasksOpen(open: boolean) {
    void updateSettings((n) => { n.widget.tasksOpen = open; });
  }

  function openMore(x: number, y: number) {
    const entries: MenuEntry[] = [
      { text: "Add task", action: () => panel?.openAdd() },
      { text: "Open dashboard", action: switchToDashboard },
      { text: "Open dashboard beside sticky", action: () => void api.openMaster(null).catch(fail) },
      "separator",
      { text: "Show completed tasks", checked: showCompleted, action: () => void updateSettings((n) => { n.appearance.showCompleted = !showCompleted; }) },
      { text: "Lock position", checked: locked, action: () => void updateSettings((n) => { n.widget.locked = !locked; }) },
      "separator",
      { text: "Settings…", action: () => void api.openMaster("settings").catch(fail) },
      { text: "Hide widget", action: hide },
    ];
    void showMenu(entries, x, y);
  }

  function startResize(e: PointerEvent) {
    if (e.button !== 0 || locked) return;
    e.preventDefault();
    try { getCurrentWindow().startResizeDragging("SouthEast").catch(() => {}); } catch { /* not inside Tauri */ }
  }

  function onWindowKey(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "n") {
      e.preventDefault();
      panel?.openAdd();
    }
  }
</script>

<svelte:window onkeydown={onWindowKey} />

<div class="note" class:locked class:tasks-closed={!tasksOpen}>
  <WidgetHeader
    {locked}
    addTitle="Add a task (Ctrl+N)"
    onadd={() => panel?.openAdd()}
    onmore={openMore}
    onunlock={() => void updateSettings((n) => { n.widget.locked = false; })}
    ondashboard={switchToDashboard}
    onminimize={minimise}
    onclose={hide}
  />

  <TaskPanel bind:this={panel} full open={tasksOpen} ontoggle={setTasksOpen} {drag} />
  <NoteText html={noteHtml} {noteId} save={saveNote} label="Sticky note text" />

  {#if !locked}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="grip" title="Drag to resize" aria-hidden="true" onpointerdown={startResize}><LineIcon name="resize" size={10} /></div>
  {/if}

  <Toast />
  <PopupMenu />
</div>
