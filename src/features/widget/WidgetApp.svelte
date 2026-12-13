<!--
  Desktop widget, Windows Sticky Notes style: a thin accent title bar (WidgetHeader) over a dark
  charcoal body with a small date line, a thin progress line, Today / Week / Month tabs (one
  section at a time) and the inline add row (opened from "+" or Ctrl+N). Event-driven: loads
  WidgetView once, then refreshes on `slate://changed` (debounced) and when the window regains
  focus. No polling. Styles live in styles/widget.css.
-->
<script lang="ts">
  import "../../styles/widget.css";
  import { onMount, tick } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
  import type { DelayChoice, Occurrence, Priority, Section, Task, WidgetSize, WidgetView } from "../../types";
  import { api, ApiError, FOCUS_ADD_EVENT, onChange } from "../../services/api";
  import { settings } from "../../stores/settings.svelte";
  import { formatBlockOn, formatLongDate, formatTime, parseDate, setFormatPrefs } from "../../utils/format";
  import LineIcon from "./LineIcon.svelte";
  import Toast from "../../components/Toast.svelte";
  import { toast } from "../../components/toast.svelte";
  import PopupMenu from "../../components/menu/PopupMenu.svelte";
  import { showMenu, type MenuEntry } from "../../components/menu/menu.svelte";
  import TaskEditor from "../tasks/TaskEditor.svelte";
  import { PRIORITY_LABELS } from "../tasks/editorModel";
  import WidgetHeader from "./WidgetHeader.svelte";
  import WidgetSectionView from "./WidgetSection.svelte";
  import RowDialogs, { type RowDialog } from "./RowDialogs.svelte";
  import { rowMenu, type QuickDelay, type RowActions } from "./rowMenu";
  import { taskOrder } from "./reorder";
  import { applyAppearance, watchColorScheme } from "./theme";
  import { dayLine, isSection, sectionPercent, SECTION_LABELS, SECTION_ORDER, TAB_LABELS } from "./tabs";
  import { shouldApplySize, windowSizeFor } from "./size";

  const REFRESH_DEBOUNCE_MS = 50;

  let view = $state<WidgetView | null>(null);
  let loadError = $state<{ code: string; message: string } | null>(null);
  let adding = $state<Section | null>(null);
  let editing = $state<{ occId: number; task: Task; occ: Occurrence } | null>(null);
  let dialog = $state<RowDialog | null>(null);
  let prefersDark = $state(false);

  const s = $derived(settings.value);
  const locked = $derived(s?.widget.locked ?? false);
  const showCompleted = $derived(s?.appearance.showCompleted ?? true);
  const showProgress = $derived(s?.appearance.showProgress ?? true);
  // Selected tab: starts on settings.widget.opensOn until the user picks one.
  let picked = $state<Section | null>(null);
  const opensOn = $derived(isSection(s?.widget.opensOn) ? s.widget.opensOn : "daily");
  const tab = $derived<Section>(picked ?? opensOn);
  const current = $derived(view?.sections.find((x) => x.section === tab));
  const pct = $derived(sectionPercent(current));
  const drag = $derived(locked ? undefined : "");

  const readout = $derived.by(() => {
    if (!view) return null;
    if (s) setFormatPrefs({ time: s.general.timeFormat, date: s.general.dateFormat });
    const d = parseDate(view.productivityDate);
    return { short: dayLine(d, s?.general.dateFormat ?? "system"), full: formatLongDate(view.productivityDate) };
  });

  const commitmentsLine = $derived.by(() => {
    if (s) setFormatPrefs({ time: s.general.timeFormat, date: s.general.dateFormat });
    const day = view?.productivityDate ?? "";
    return (view?.commitmentsToday ?? []).map((b) => formatBlockOn(b, day)).join(" · ");
  });

  $effect(() => {
    if (!s) return;
    applyAppearance(s.appearance, prefersDark);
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

  // ---- data loading ---------------------------------------------------------------------------
  let seq = 0;
  let refreshTimer: ReturnType<typeof setTimeout> | null = null;

  function errInfo(e: unknown) {
    return e instanceof ApiError ? { code: e.code, message: e.message } : { code: "unknown", message: message(e) };
  }
  function message(e: unknown) { return e instanceof Error ? e.message : String(e); }

  async function load() {
    const mine = ++seq;
    try {
      const v = await api.widgetView();
      if (mine !== seq) return;
      view = v;
      loadError = null;
    } catch (e) {
      if (mine !== seq) return;
      loadError = errInfo(e);
    }
  }

  function scheduleRefresh() {
    if (refreshTimer) clearTimeout(refreshTimer);
    refreshTimer = setTimeout(() => { refreshTimer = null; void load(); }, REFRESH_DEBOUNCE_MS);
  }

  onMount(() => {
    let disposed = false;
    const cleanups: (() => void)[] = [];
    const keep = (un: () => void) => (disposed ? un() : cleanups.push(un));
    settings.start().catch((e) => { if (!loadError) loadError = errInfo(e); });
    void load();
    onChange(() => scheduleRefresh()).then(keep, () => {});
    try {
      listen<{ section?: Section } | null>(FOCUS_ADD_EVENT, (ev) => openAdd(ev.payload?.section ?? undefined)).then(keep, () => {});
    } catch { /* not running inside Tauri */ }
    const onFocus = () => scheduleRefresh();
    window.addEventListener("focus", onFocus);
    cleanups.push(() => window.removeEventListener("focus", onFocus));
    cleanups.push(watchColorScheme((d) => (prefersDark = d)));
    return () => {
      disposed = true;
      cleanups.forEach((f) => f());
      if (refreshTimer) clearTimeout(refreshTimer);
    };
  });

  // ---- optimistic helpers -------------------------------------------------------------------
  function patchOcc(id: number, p: Partial<Occurrence>) {
    for (const sec of view?.sections ?? []) {
      for (const o of sec.items) if (o.id === id) Object.assign(o, p);
      for (const o of sec.overdue) if (o.id === id) Object.assign(o, p);
    }
  }
  function sectionOf(id: number) {
    return view?.sections.find((sec) => sec.items.some((o) => o.id === id));
  }
  async function fail(e: unknown) {
    toast.error(message(e));
    await load();
  }
  function pendingState(o: Occurrence): Occurrence["state"] {
    return o.delayCount > 0 ? "delayed" : o.isOverdue ? "overdue" : "pending";
  }

  // ---- actions --------------------------------------------------------------------------------
  async function toggle(o: Occurrence) {
    const wasDone = o.state === "completed";
    const sec = sectionOf(o.id);
    const before = { state: o.state, outcome: o.outcome, completedUtc: o.completedUtc };
    patchOcc(o.id, wasDone
      ? { state: pendingState(o), outcome: "pending", completedUtc: null }
      : { state: "completed", outcome: "completed", completedUtc: new Date().toISOString() });
    if (sec) sec.completed = Math.max(0, Math.min(sec.total, sec.completed + (wasDone ? -1 : 1)));
    try {
      if (wasDone) {
        await api.uncompleteOccurrence(o.id);
        toast.show("Marked incomplete", { undo: () => api.completeOccurrence(o.id) });
      } else {
        await api.completeOccurrence(o.id);
        toast.show("Completed", { undo: () => api.uncompleteOccurrence(o.id) });
      }
    } catch (e) {
      patchOcc(o.id, before);
      await fail(e);
    }
  }

  async function delay(o: Occurrence, choice: DelayChoice, note: string | null) {
    const r = await api.delayOccurrence(o.id, choice, note);
    const d = new Date(r?.effectiveDeadlineUtc ?? "");
    const label = Number.isNaN(d.getTime()) ? "Delayed" : `Delayed to ${d.toLocaleDateString(undefined, { weekday: "short" })} ${formatTime(d)}`;
    toast.show(label, { undo: () => api.undoDelay(o.id) });
  }

  async function quickDelay(o: Occurrence, kind: QuickDelay) {
    try { await delay(o, { kind }, null); } catch (e) { await fail(e); }
  }

  async function skip(o: Occurrence, reason: string | null) {
    await api.skipOccurrence(o.id, reason);
    toast.show("Skipped", { undo: () => api.unskipOccurrence(o.id) });
  }

  async function unskip(o: Occurrence) {
    try {
      await api.unskipOccurrence(o.id);
      toast.show("Unskipped", { undo: () => api.skipOccurrence(o.id, o.skipReason) });
    } catch (e) { await fail(e); }
  }

  async function setPriority(o: Occurrence, p: Priority) {
    if (o.priority === p) return;
    const prev = o.priority;
    for (const sec of view?.sections ?? []) for (const x of [...sec.items, ...sec.overdue]) if (x.taskId === o.taskId) x.priority = p;
    try {
      await api.setPriority(o.taskId, p);
      toast.show(`Priority: ${PRIORITY_LABELS[p]}`, { undo: () => api.setPriority(o.taskId, prev) });
    } catch (e) { await fail(e); }
  }

  async function duplicate(o: Occurrence) {
    try {
      await api.duplicateTask(o.taskId);
      toast.show("Duplicated");
    } catch (e) { await fail(e); }
  }

  async function archive(o: Occurrence) {
    if (view) {
      for (const sec of view.sections) {
        sec.items = sec.items.filter((x) => x.taskId !== o.taskId);
        sec.overdue = sec.overdue.filter((x) => x.taskId !== o.taskId);
      }
    }
    try {
      await api.archiveTask(o.taskId);
      toast.show("Archived", { undo: () => api.restoreTask(o.taskId) });
    } catch (e) { await fail(e); }
  }

  async function remove(o: Occurrence) {
    await api.deleteTask(o.taskId);
    toast.show("Deleted");
  }

  async function edit(o: Occurrence) {
    try {
      const task = await api.getTask(o.taskId);
      adding = null;
      editing = { occId: o.id, task, occ: o };
    } catch (e) { await fail(e); }
  }

  async function endEdit(saved: boolean) {
    const id = editing?.occId;
    editing = null;
    if (saved) toast.show("Saved");
    await tick();
    if (id != null) document.querySelector<HTMLElement>(`.row[data-row-id="${id}"]`)?.focus();
  }

  const actions: RowActions = {
    edit: (o) => void edit(o),
    toggle: (o) => void toggle(o),
    delay: (o, k) => void quickDelay(o, k),
    delayCustom: (o) => (dialog = { kind: "delay", occ: o }),
    skip: (o) => (dialog = { kind: "skip", occ: o }),
    unskip: (o) => void unskip(o),
    setPriority: (o, p) => void setPriority(o, p),
    duplicate: (o) => void duplicate(o),
    archive: (o) => void archive(o),
    remove: (o) => (dialog = { kind: "delete", occ: o }),
  };

  function openRowMenu(o: Occurrence, x: number, y: number) {
    void showMenu(rowMenu(o, actions), x, y);
  }

  async function reorder(section: Section, orderedIds: number[]) {
    const sec = view?.sections.find((x) => x.section === section);
    if (!sec) return;
    const byId = new Map(sec.items.map((o) => [o.id, o]));
    sec.items = orderedIds.map((id) => byId.get(id)).filter((o): o is Occurrence => !!o);
    try { await api.reorderTasks(section, taskOrder(sec.items)); } catch (e) { await fail(e); }
  }

  /** Opens the add box (on the given section's tab, else the current tab) and focuses it. */
  function openAdd(section?: Section) {
    editing = null;
    const target = section ?? tab;
    picked = target;
    adding = target;
    void tick().then(() => document.querySelector<HTMLElement>(".add-box input")?.focus());
  }

  function selectTab(sec: Section) {
    picked = sec;
    if (adding && adding !== sec) adding = sec;
  }

  function onTabKey(e: KeyboardEvent) {
    const i = SECTION_ORDER.indexOf(tab);
    let next: Section | null = null;
    if (e.key === "ArrowRight") next = SECTION_ORDER[(i + 1) % SECTION_ORDER.length];
    else if (e.key === "ArrowLeft") next = SECTION_ORDER[(i + SECTION_ORDER.length - 1) % SECTION_ORDER.length];
    else if (e.key === "Home") next = SECTION_ORDER[0];
    else if (e.key === "End") next = SECTION_ORDER[SECTION_ORDER.length - 1];
    if (!next) return;
    e.preventDefault();
    selectTab(next);
    void tick().then(() => document.getElementById(`tab-${next}`)?.focus());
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

  function openMore(x: number, y: number) {
    const entries: MenuEntry[] = [
      { text: "Add task", action: () => openAdd() },
      { text: "Switch to dashboard", action: switchToDashboard },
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
      openAdd();
    }
  }
</script>

<svelte:window onkeydown={onWindowKey} />

{#snippet editSlot(o: Occurrence)}
  {#if editing && editing.occId === o.id}
    <TaskEditor
      mode="edit"
      task={editing.task}
      occurrence={editing.occ}
      onsaved={() => void endEdit(true)}
      oncancel={() => void endEdit(false)}
    />
  {/if}
{/snippet}

<div class="note" class:locked>
  <WidgetHeader
    {locked}
    addTitle="Add a task to {SECTION_LABELS[tab]} (Ctrl+N)"
    onadd={() => openAdd()}
    onmore={openMore}
    onunlock={() => void updateSettings((n) => { n.widget.locked = false; })}
    ondashboard={switchToDashboard}
    onminimize={minimise}
    onclose={hide}
  />

  {#if loadError && !view}
    <div class="state" role="alert">
      <LineIcon name="alert" size={20} />
      {#if loadError.code === "unavailable"}
        <p class="state-title">Slate can't open its data</p>
        <p class="state-text">Nothing has been changed or lost. Open Slate to see what happened and how to recover.</p>
        <button type="button" class="w-btn state-btn" onclick={() => void api.openMaster("settings").catch(() => {})}>Open Slate</button>
      {:else}
        <p class="state-title">Couldn't load tasks</p>
        <p class="state-text">{loadError.message}</p>
        <button type="button" class="w-btn state-btn" onclick={() => void load()}>Try again</button>
      {/if}
    </div>
  {:else if view && readout}
    <div class="dateline" data-tauri-drag-region={drag}>
      <time class="day" datetime={view.productivityDate} title={readout.full}>{readout.short}</time>
      {#if showProgress}
        <span class="sep" aria-hidden="true">·</span>
        <span class="done" aria-hidden="true"><span class="count">{current?.completed ?? 0}/{current?.total ?? 0}</span> done</span>
      {/if}
    </div>
    {#if showProgress}
      <div class="progress" role="progressbar" aria-label="{SECTION_LABELS[tab]} progress"
        aria-valuemin="0" aria-valuemax="100" aria-valuenow={pct}
        aria-valuetext="{current?.completed ?? 0} of {current?.total ?? 0} done">
        <span class="progress-fill" style:width="{pct}%"></span>
      </div>
    {/if}
    {#if commitmentsLine}
      <div class="commit-line" data-tauri-drag-region={drag}>
        <LineIcon name="clock" size={10} />
        <span class="commitments" title={commitmentsLine} data-testid="commitments">{commitmentsLine}</span>
      </div>
    {/if}

    <div class="tabs" role="tablist" aria-label="Sections">
      {#each SECTION_ORDER as sec (sec)}
        {@const data = view.sections.find((x) => x.section === sec)}
        <button
          type="button" role="tab" id="tab-{sec}" class="tab"
          aria-selected={tab === sec} aria-controls="widget-panel" tabindex={tab === sec ? 0 : -1}
          aria-label="{SECTION_LABELS[sec]}, {data?.completed ?? 0} of {data?.total ?? 0} done"
          title="{data?.completed ?? 0}/{data?.total ?? 0} done"
          onclick={() => selectTab(sec)} onkeydown={onTabKey}
        >{TAB_LABELS[sec]}</button>
      {/each}
    </div>

    <div class="scroll" id="widget-panel" role="tabpanel" aria-labelledby="tab-{tab}">
      {#if current}
        {#key current.section}
          <WidgetSectionView
            data={current}
            {showCompleted}
            editingId={editing?.occId ?? null}
            editor={editSlot}
            onreorder={reorder}
            ontoggle={actions.toggle}
            onedit={actions.edit}
            onmenu={openRowMenu}
            onarchive={actions.archive}
          />
        {/key}
      {/if}
    </div>

    {#if adding}
      <div class="add-box">
        <span class="add-plus" aria-hidden="true"><LineIcon name="plus" size={11} /></span>
        <span class="add-hint" aria-hidden="true"><LineIcon name="enter" size={10} />to add</span>
        <TaskEditor
          compact
          initialSection={adding}
          onsaved={() => toast.show("Added")}
          oncancel={() => (adding = null)}
        />
      </div>
    {/if}
  {:else}
    <div class="scroll" aria-busy="true"></div>
  {/if}

  {#if !locked}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="grip" title="Drag to resize" aria-hidden="true" onpointerdown={startResize}><LineIcon name="resize" size={10} /></div>
  {/if}

  <Toast />
  {#if dialog}
    <RowDialogs
      {dialog}
      onclose={() => (dialog = null)}
      ondelay={(o, until, note) => delay(o, { kind: "custom", until_utc: until }, note)}
      onskip={skip}
      ondelete={remove}
    />
  {/if}
  <PopupMenu />
</div>
