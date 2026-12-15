<!--
  Master window shell (Slate Retro, simpler pass): the window is undecorated, so the thin
  sage title bar is the drag region (double-click toggles maximise) and carries the logo,
  the theme key, then (after a gap) the "Switch to sticky view" key immediately left of
  minimise / maximise / close.
  Below it: the sidebar (New task, search, navigation), the current view and the task
  detail panel. Shows the recovery screen instead when the database could not be opened.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api, NAVIGATE_EVENT } from "../../services/api";
  import type { AppInfo } from "../../types";
  import { settings } from "../../stores/settings.svelte";
  import { setFormatPrefs } from "../../utils/format";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import Dialog from "../../components/master/Dialog.svelte";
  import TaskEditor from "../tasks/TaskEditor.svelte";
  import Sidebar from "./Sidebar.svelte";
  import Overview from "./Overview.svelte";
  import Recovery from "./Recovery.svelte";
  import Library from "../history/Library.svelte";
  import TasksView from "./TasksView.svelte";
  import NotesLibrary from "../notes-library/NotesLibrary.svelte";
  import NoteSearchResults from "../notes-library/NoteSearchResults.svelte";
  import PixelIcon from "./PixelIcon.svelte";
  import LineIcon from "../../components/LineIcon.svelte";
  import { applyContrast, watchContrast } from "../widget/theme";
  import TaskDetailPanel from "../history/TaskDetailPanel.svelte";
  import CalendarView from "../calendar/CalendarView.svelte";
  import SchedulePage from "../schedule/SchedulePage.svelte";
  import SettingsView from "../settings/SettingsView.svelte";
  import { nav, parseRoute, type NavigatePayload } from "./nav.svelte";
  import "../../styles/master.css";

  let phase = $state<"loading" | "ready" | "recovery">("loading");
  let info = $state<AppInfo | null>(null);
  let bootError = $state<{ code: string; message: string } | null>(null);
  let narrow = $state(false);
  let systemDark = $state(false);
  let systemMore = $state(false);
  let sidebar = $state<ReturnType<typeof Sidebar> | null>(null);

  let maximized = $state(false);

  const initial = parseRoute(typeof location !== "undefined" ? location.hash : null);
  if (initial) nav.route(initial);

  /** Window keys; failures (e.g. outside Tauri) are ignored. */
  function win(fn: (w: ReturnType<typeof getCurrentWindow>) => Promise<unknown>) {
    try { void fn(getCurrentWindow()).catch(() => {}); } catch { /* not running in Tauri */ }
  }
  async function syncMaximized() {
    try { maximized = await getCurrentWindow().isMaximized(); } catch { /* not running in Tauri */ }
  }
  function toggleMaximize() {
    win(async (w) => { await w.toggleMaximize(); await syncMaximized(); });
  }
  /** Double-click on empty title-bar space toggles maximise (keys and the search field are excluded). */
  function onTitleDblClick(e: MouseEvent) {
    if ((e.target as HTMLElement).closest("button, input, label, select, a")) return;
    toggleMaximize();
  }

  onMount(() => {
    const cleanups: (() => void)[] = [];
    const mqDark = window.matchMedia("(prefers-color-scheme: dark)");
    const mqNarrow = window.matchMedia("(max-width: 820px)");
    systemDark = mqDark.matches;
    narrow = mqNarrow.matches;
    const onDark = (e: MediaQueryListEvent) => (systemDark = e.matches);
    const onNarrow = (e: MediaQueryListEvent) => (narrow = e.matches);
    mqDark.addEventListener?.("change", onDark);
    mqNarrow.addEventListener?.("change", onNarrow);
    cleanups.push(() => { mqDark.removeEventListener?.("change", onDark); mqNarrow.removeEventListener?.("change", onNarrow); });
    cleanups.push(watchContrast((more) => (systemMore = more)));
    const onResize = () => void syncMaximized();
    window.addEventListener("resize", onResize);
    cleanups.push(() => window.removeEventListener("resize", onResize));
    void syncMaximized();

    listen<NavigatePayload>(NAVIGATE_EVENT, (e) => nav.apply(e.payload ?? {}))
      .then((un) => cleanups.push(un))
      .catch(() => {});

    void boot();
    return () => cleanups.forEach((f) => f());
  });

  async function boot() {
    try {
      info = await api.appInfo();
    } catch (e) {
      bootError = { code: (e as { code?: string }).code ?? "unknown", message: e instanceof Error ? e.message : String(e) };
      phase = "recovery";
      return;
    }
    if (info.dbError) { phase = "recovery"; return; }
    phase = "ready";
    try { await settings.start(); } catch { /* views show their own errors */ }
  }

  /** Quick light/dark toggle (the full choice incl. "system" stays in Settings > Appearance). */
  function toggleTheme() {
    const next = theme === "dark" ? "light" : "dark";
    void settings.update((s) => { s.appearance.theme = next; }).catch(() => {});
  }

  // Apply theme, animation preference and date/time formats from settings.
  let theme = $derived.by(() => {
    const t = settings.value?.appearance.theme ?? "system";
    return t === "system" ? (systemDark ? "dark" : "light") : t;
  });
  let fmtKey = $derived(`${settings.value?.general.timeFormat ?? "system"}|${settings.value?.general.dateFormat ?? "system"}`);
  $effect(() => {
    const root = document.documentElement;
    const a = settings.value?.appearance;
    root.dataset.theme = theme;
    root.style.colorScheme = theme;
    root.dataset.lcd = a?.lcdTint ?? "sage";
    root.dataset.texture = a?.pixelTexture ?? "subtle";
    root.dataset.fontSize = a?.fontSize ?? "medium";
    root.dataset.animations = settings.value?.appearance.animations === false ? "off" : "on";
    applyContrast(a?.highContrast, systemMore, root);
  });
  $effect.pre(() => {
    const g = settings.value?.general;
    if (g) setFormatPrefs({ time: g.timeFormat, date: g.dateFormat });
  });

  function skipToContent(e: MouseEvent) {
    e.preventDefault();
    document.getElementById("content")?.focus();
  }

  function onGlobalKey(e: KeyboardEvent) {
    if (phase !== "ready") return;
    const mod = e.ctrlKey || e.metaKey;
    if (mod && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "f") {
      e.preventDefault();
      sidebar?.focusSearch();
    } else if (mod && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "n") {
      e.preventDefault();
      if (!nav.editor) nav.openEditor({ mode: "create" });
    } else if (e.key === "Escape" && !e.defaultPrevented) {
      if (nav.editor) nav.closeEditor();
      else if (nav.taskId != null) nav.closeTask();
    }
  }
</script>

<svelte:window onkeydown={onGlobalKey} />

{#if phase === "recovery"}
  <Recovery {info} error={bootError} />
{:else if phase === "ready"}
  <div class="master" class:narrow>
    <a class="skip-link" href="#content" onclick={skipToContent}>Skip to content</a>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <header class="titlebar" data-tauri-drag-region="deep" ondblclick={onTitleDblClick}>
      <span class="wordmark"><PixelIcon name="logo" size={18} /><span>Slate</span></span>
      <span class="titlebar-space"></span>
      <button type="button" class="tb-key theme-toggle" onclick={toggleTheme}
        title={theme === "dark" ? "Switch to light mode" : "Switch to dark mode"} aria-label={theme === "dark" ? "Switch to light mode" : "Switch to dark mode"}>
        <PixelIcon name={theme === "dark" ? "light" : "backlit"} />
      </button>
      <span class="tb-sep" aria-hidden="true"></span>
      <!-- The mode key sits right next to the window keys, as the sticky's dashboard key does. -->
      <button type="button" class="tb-key switch-sticky" onclick={() => void api.switchToSticky().catch(() => {})}
        title="Switch to sticky view: close the dashboard and show the sticky note" aria-label="Switch to sticky view">
        <LineIcon name="sticky" />
      </button>
      <button type="button" class="tb-key" aria-label="Minimise" title="Minimise" onclick={() => win((w) => w.minimize())}><PixelIcon name="minimize" /></button>
      <button type="button" class="tb-key" aria-label={maximized ? "Restore" : "Maximise"} title={maximized ? "Restore" : "Maximise"} onclick={toggleMaximize}><PixelIcon name="maximize" /></button>
      <button type="button" class="tb-key" aria-label="Close" title="Close" onclick={() => win((w) => w.close())}><PixelIcon name="close" /></button>
    </header>

    <div class="master-body">
      <Sidebar collapsed={narrow} bind:this={sidebar} />
      <main class="content" id="content" tabindex="-1">
        {#key fmtKey}
          {#if nav.view === "overview"}<Overview />
          {:else if nav.view === "schedule"}<SchedulePage />
          {:else if nav.view === "tasks"}<TasksView />
          {:else if nav.view === "notes"}<NotesLibrary />
          {:else if nav.view === "history"}<Library status={nav.historyStatus} title="History" chips onstatus={(s) => (nav.historyStatus = s)} />
          {:else if nav.view === "search"}
            <Library status={null} title="Search results" text={nav.search}>
              {#snippet before()}<NoteSearchResults text={nav.search} />{/snippet}
            </Library>
          {:else if nav.view === "calendar"}<CalendarView />
          {:else if nav.view === "settings"}<SettingsView />
          {/if}
        {/key}
      </main>
      {#if nav.taskId != null}
        <TaskDetailPanel taskId={nav.taskId} onclose={() => nav.closeTask()} />
      {/if}
    </div>
  </div>

  {#if nav.editor}
    {@const r = nav.editor}
    <Dialog title={r.mode === "edit" ? (r.occurrence ? "Edit this occurrence" : "Edit task") : "New task"} variant="sheet" onclose={() => nav.closeEditor()}>
      <TaskEditor
        mode={r.mode} task={r.task} occurrence={r.occurrence} initialDate={r.initialDate}
        initialSection={settings.value?.tasks.defaultSection}
        onsaved={(t) => { nav.closeEditor(); if (r.mode === "create") nav.openTask(t.id); }}
        oncancel={() => nav.closeEditor()}
      />
    </Dialog>
  {/if}
{:else}
  <div class="master-loading" aria-busy="true"></div>
{/if}
