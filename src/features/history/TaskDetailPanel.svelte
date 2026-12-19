<!-- Task detail side panel: definition, schedule history, current occurrence actions, history. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { api, onChange } from "../../services/api";
  import type { ActivityEvent, DelayChoice, Occurrence, TaskDetail } from "../../types";
  import { formatDate, formatDateTime } from "../../utils/format";
  import LineIcon from "../../components/LineIcon.svelte";
  import Dialog from "../../components/master/Dialog.svelte";
  import ConfirmDialog from "../../components/master/ConfirmDialog.svelte";
  import Menu, { type MenuItem } from "../../components/master/Menu.svelte";
  import StatusPill from "./StatusPill.svelte";
  import { PRIORITY_LABEL, SECTION_LABEL, scheduleSummary } from "./labels";
  import { describeEvent, eventTime } from "../dashboard/overview";
  import { nav } from "../dashboard/nav.svelte";

  let { taskId, onclose }: { taskId: number; onclose: () => void } = $props();

  // Same size as the first page taskDetail returns, so pages line up.
  const MORE_SIZE = 25;

  let detail = $state<TaskDetail | null>(null);
  let history = $state<Occurrence[]>([]);
  let error = $state<string | null>(null);
  let actionError = $state<string | null>(null);
  let loadingMore = $state(false);
  let dialog = $state<null | "scope" | "skip" | "delay" | "delete">(null);
  let skipReason = $state("");
  let delayUntil = $state("");
  let panel: HTMLElement;
  let token = 0;

  async function load() {
    const my = ++token;
    try {
      const d = await api.taskDetail(taskId);
      if (my !== token) return;
      detail = d;
      // Keep any extra pages already loaded, refreshed entries first.
      const fresh = new Map(d.history.map((o) => [o.id, o]));
      const extra = history.filter((o) => !fresh.has(o.id));
      history = [...d.history, ...extra];
      error = null;
    } catch (e) {
      if (my === token) error = e instanceof Error ? e.message : String(e);
    }
  }

  let lastId: number | undefined;
  $effect(() => {
    if (taskId !== lastId) {
      lastId = taskId;
      detail = null;
      history = [];
      void load();
    }
  });

  onMount(() => {
    panel?.focus();
    const un = onChange((e) => { if (e.scopes.some((s) => s === "tasks" || s === "occurrences" || s === "data" || s === "day")) void load(); });
    return () => { void un.then((f) => f()); };
  });

  async function loadMore() {
    if (!detail) return;
    loadingMore = true;
    try {
      const page = Math.floor(history.length / MORE_SIZE);
      const r = await api.queryLibrary({
        text: null, categoryId: null, frequency: null, status: null, priority: null, scheduledFrom: null, scheduledTo: null,
        completedFrom: null, completedTo: null, taskId: detail.task.id, sort: "scheduled", descending: true, page, pageSize: MORE_SIZE,
      });
      const seen = new Set(history.map((o) => o.id));
      history = [...history, ...r.items.filter((o) => !seen.has(o.id))];
    } catch (e) {
      actionError = e instanceof Error ? e.message : String(e);
    } finally {
      loadingMore = false;
    }
  }

  async function act(fn: () => Promise<unknown>) {
    actionError = null;
    try {
      await fn();
      await load();
    } catch (e) {
      actionError = e instanceof Error ? e.message : String(e);
    }
  }

  function edit() {
    if (!detail) return;
    if (detail.task.schedule.recurring && detail.current) dialog = "scope";
    else nav.openEditor({ mode: "edit", task: detail.task });
  }

  function editScope(thisOnly: boolean) {
    if (!detail) return;
    dialog = null;
    nav.openEditor({ mode: "edit", task: detail.task, occurrence: thisOnly && detail.current ? detail.current : undefined });
  }

  function delay(choice: DelayChoice) {
    const cur = detail?.current;
    if (cur) void act(() => api.delayOccurrence(cur.id, choice, null));
  }

  let delayItems = $derived<MenuItem[]>([
    { label: "1 hour", onselect: () => delay({ kind: "one_hour" }) },
    { label: "3 hours", onselect: () => delay({ kind: "three_hours" }) },
    { label: "Tomorrow", onselect: () => delay({ kind: "tomorrow" }) },
    { label: "Next week", onselect: () => delay({ kind: "next_week" }) },
    { label: "Custom date and time…", onselect: () => { delayUntil = ""; dialog = "delay"; } },
  ]);

  let events = $derived(detail?.events ?? []);
  let completions = $derived(events.filter((e) => e.kind === "completed"));
  let delays = $derived(events.filter((e) => e.kind === "delayed"));
  let skips = $derived(events.filter((e) => e.kind === "skipped"));
  let changes = $derived(events.filter((e) => !["completed", "delayed", "skipped"].includes(e.kind)));
  let now = $derived.by(() => { void detail; return new Date(); });

  function reasonOf(e: ActivityEvent): string | null {
    const r = e.payload?.reason;
    return typeof r === "string" && r ? r : null;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape" && dialog === null) { e.stopPropagation(); onclose(); }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside class="detail-panel" aria-labelledby="detail-title" tabindex="-1" bind:this={panel} {onkeydown}>
  <header class="detail-head">
    <h2 id="detail-title">{detail?.task.title ?? "Task"}</h2>
    <button type="button" class="icon-btn" aria-label="Close details" onclick={onclose}><LineIcon name="close" size={16} /></button>
  </header>

  {#if error}
    <p class="banner banner-error" role="alert">Couldn’t load this task: {error}</p>
  {:else if !detail}
    <p class="muted pad">Loading…</p>
  {:else}
    {@const t = detail.task}
    {@const cur = detail.current}
    <div class="detail-body">
      <div class="detail-actions" role="toolbar" aria-label="Task actions">
        <button type="button" class="btn btn-sm" onclick={edit} disabled={!!t.archivedUtc}><LineIcon name="edit" size={14} /> Edit</button>
        {#if !t.archivedUtc}
          <button type="button" class="btn btn-sm" onclick={() => act(() => api.setTaskPaused(t.id, !t.paused))}>
            <LineIcon name={t.paused ? "play" : "pause"} size={14} /> {t.paused ? "Resume" : "Pause"}
          </button>
        {/if}
        <button type="button" class="btn btn-sm" onclick={() => act(async () => { const c = await api.duplicateTask(t.id); nav.openTask(c.id); })}><LineIcon name="copy" size={14} /> Duplicate</button>
        {#if t.archivedUtc}
          <button type="button" class="btn btn-sm" onclick={() => act(() => api.restoreTask(t.id))}><LineIcon name="undo" size={14} /> Restore</button>
        {:else}
          <button type="button" class="btn btn-sm" onclick={() => act(() => api.archiveTask(t.id))}><LineIcon name="archive" size={14} /> Archive</button>
        {/if}
        <button type="button" class="btn btn-sm btn-danger-ghost" onclick={() => (dialog = "delete")}><LineIcon name="trash" size={14} /> Delete</button>
      </div>
      {#if actionError}<p class="banner banner-error" role="alert">{actionError}</p>{/if}

      <dl class="kv">
        <dt>Schedule</dt><dd>{scheduleSummary(t.schedule)}{#if t.paused} <span class="tag">paused</span>{/if}{#if t.archivedUtc} <span class="tag">archived</span>{/if}</dd>
        <dt>Section</dt><dd>{SECTION_LABEL[t.section]}</dd>
        <dt>Priority</dt><dd><span class={`prio prio-${t.priority}`}>{PRIORITY_LABEL[t.priority]}</span></dd>
        <dt>Category</dt><dd>{t.categoryName ?? "—"}</dd>
        {#if t.schedule.reminderTime}<dt>Reminder</dt><dd>{t.schedule.reminderTime}</dd>{/if}
        <dt>Next scheduled</dt><dd>{detail.nextScheduledDate ? formatDate(detail.nextScheduledDate, { weekday: true, year: true }) : "None"}</dd>
        <dt>Created</dt><dd>{formatDateTime(t.createdUtc)}</dd>
        <dt>Modified</dt><dd>{formatDateTime(t.updatedUtc)}</dd>
      </dl>

      {#if t.notes}
        <section class="detail-sec"><h3>Notes</h3><p class="notes">{t.notes}</p></section>
      {/if}

      {#if cur}
        <section class="detail-sec" aria-labelledby="cur-h">
          <h3 id="cur-h">Current occurrence</h3>
          <div class="current-occ">
            <div>
              <div>{formatDate(cur.scheduledDate, { weekday: true })} <StatusPill occ={cur} /></div>
              <div class="muted small">Due {formatDateTime(cur.effectiveDeadlineUtc)}{#if cur.effectiveDeadlineUtc !== cur.originalDeadlineUtc}{` (originally ${formatDateTime(cur.originalDeadlineUtc)})`}{/if}</div>
            </div>
            <div class="row-actions">
              {#if cur.outcome === "completed"}
                <button type="button" class="btn btn-sm" onclick={() => act(() => api.uncompleteOccurrence(cur.id))}><LineIcon name="undo" size={14} /> Mark not done</button>
              {:else if cur.outcome === "skipped"}
                <button type="button" class="btn btn-sm" onclick={() => act(() => api.unskipOccurrence(cur.id))}><LineIcon name="undo" size={14} /> Undo skip</button>
              {:else if cur.outcome === "pending"}
                <button type="button" class="btn btn-sm btn-primary" onclick={() => act(() => api.completeOccurrence(cur.id))}><LineIcon name="check" size={14} /> Complete</button>
                <button type="button" class="btn btn-sm" onclick={() => { skipReason = ""; dialog = "skip"; }}><LineIcon name="skip" size={14} /> Skip</button>
                <Menu label="Delay" items={delayItems} />
                {#if cur.delayCount > 0}
                  <button type="button" class="btn btn-sm btn-ghost" onclick={() => act(() => api.undoDelay(cur.id))}>Undo delay</button>
                {/if}
              {/if}
            </div>
          </div>
        </section>
      {/if}

      <section class="detail-sec" aria-labelledby="hist-h">
        <h3 id="hist-h">History <span class="muted">{detail.historyTotal}</span></h3>
        {#if history.length === 0}
          <p class="muted small">No past occurrences yet.</p>
        {:else}
          <ul class="occ-list">
            {#each history as o (o.id)}
              <li>
                <span class="occ-date">{formatDate(o.scheduledDate, { weekday: true, year: true })}</span>
                <StatusPill occ={o} />
                <span class="muted small">{o.completedUtc ? `Completed ${formatDateTime(o.completedUtc)}` : o.skipReason ? `Reason: ${o.skipReason}` : ""}</span>
                {#if o.title !== t.title}<span class="muted small" title="Title at the time">as ‘{o.title}’</span>{/if}
              </li>
            {/each}
          </ul>
          {#if history.length < detail.historyTotal}
            <button type="button" class="btn btn-sm" onclick={loadMore} disabled={loadingMore}>{loadingMore ? "Loading…" : `Load more (${detail.historyTotal - history.length} more)`}</button>
          {/if}
        {/if}
      </section>

      {#if completions.length}
        <section class="detail-sec"><h3>Completions</h3>
          <ul class="ev-list">{#each completions as e (e.id)}<li>{formatDateTime(e.atUtc)}</li>{/each}</ul>
        </section>
      {/if}
      {#if delays.length}
        <section class="detail-sec"><h3>Delays</h3>
          <ul class="ev-list">{#each delays as e (e.id)}<li>{describeEvent(e, now)} <span class="muted">· {eventTime(e.atUtc, now)}</span>{#if typeof e.payload?.note === "string" && e.payload.note}<div class="muted small">{e.payload.note}</div>{/if}</li>{/each}</ul>
        </section>
      {/if}
      {#if skips.length}
        <section class="detail-sec"><h3>Skips</h3>
          <ul class="ev-list">{#each skips as e (e.id)}<li>{eventTime(e.atUtc, now)}: {reasonOf(e) ?? "no reason given"}</li>{/each}</ul>
        </section>
      {/if}

      {#if detail.revisions.length > 1}
        <section class="detail-sec"><h3>Schedule history</h3>
          <ul class="ev-list">
            {#each detail.revisions as r (r.id)}
              <li class:muted={!r.active}>From {formatDate(r.effectiveFrom, { year: true })}: {scheduleSummary(r.schedule)}{#if r.titleSnapshot !== t.title} · ‘{r.titleSnapshot}’{/if}</li>
            {/each}
          </ul>
        </section>
      {/if}
      {#if changes.length}
        <section class="detail-sec"><h3>Changes</h3>
          <ul class="ev-list">{#each changes as e (e.id)}<li>{describeEvent(e, now)} <span class="muted">· {eventTime(e.atUtc, now)}</span></li>{/each}</ul>
        </section>
      {/if}
    </div>
  {/if}
</aside>

{#if detail && dialog === "scope"}
  <Dialog title="Edit recurring task" onclose={() => (dialog = null)} width={400}>
    <p class="dlg-msg">Which occurrences should this change apply to? Completed history is never changed.</p>
    <div class="choice-list">
      <button type="button" class="btn" onclick={() => editScope(true)} data-autofocus>This occurrence only</button>
      <button type="button" class="btn" onclick={() => editScope(false)}>This and future occurrences</button>
    </div>
  </Dialog>
{/if}

{#if detail?.current && dialog === "skip"}
  {@const cur = detail.current}
  <Dialog title="Skip this occurrence" onclose={() => (dialog = null)} width={400}>
    <label class="field">Reason (optional)
      <textarea rows="3" bind:value={skipReason} data-autofocus maxlength="500"></textarea>
    </label>
    {#snippet footer()}
      <button type="button" class="btn" onclick={() => (dialog = null)}>Cancel</button>
      <button type="button" class="btn btn-primary" onclick={() => { dialog = null; void act(() => api.skipOccurrence(cur.id, skipReason.trim() || null)); }}>Skip</button>
    {/snippet}
  </Dialog>
{/if}

{#if detail?.current && dialog === "delay"}
  <Dialog title="Delay until" onclose={() => (dialog = null)} width={360}>
    <label class="field">Date and time <input type="datetime-local" bind:value={delayUntil} data-autofocus /></label>
    {#snippet footer()}
      <button type="button" class="btn" onclick={() => (dialog = null)}>Cancel</button>
      <button type="button" class="btn btn-primary" disabled={!delayUntil}
        onclick={() => { dialog = null; delay({ kind: "custom", until_utc: new Date(delayUntil).toISOString() }); }}>Delay</button>
    {/snippet}
  </Dialog>
{/if}

{#if detail && dialog === "delete"}
  {@const t = detail.task}
  <ConfirmDialog
    title="Delete task permanently?"
    message={`“${t.title}” and all of its history will be deleted. This cannot be undone. Archive it instead to keep the history.`}
    confirmLabel="Delete permanently" danger
    oncancel={() => (dialog = null)}
    onconfirm={async () => { await api.deleteTask(t.id); dialog = null; onclose(); }}
  />
{/if}
