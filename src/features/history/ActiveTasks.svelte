<!-- Active task definitions: search, section filter, sort, bulk actions. -->
<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { api, onChange } from "../../services/api";
  import type { LibrarySort, Priority, Section, Task } from "../../types";
  import LineIcon from "../../components/LineIcon.svelte";
  import ConfirmDialog from "../../components/master/ConfirmDialog.svelte";
  import { PRIORITY_LABEL, PRIORITY_ORDER, SECTION_LABEL, scheduleSummary } from "./labels";
  import { nav } from "../dashboard/nav.svelte";

  /** Optional view switcher (Active / Archive keys) rendered in the header. */
  let { tabs = undefined }: { tabs?: Snippet } = $props();

  type Sort = Extract<LibrarySort, "alphabetical" | "created" | "priority" | "manual">;

  let text = $state("");
  let applied = $state("");
  let section = $state<Section | null>(null);
  let sort = $state<Sort>("manual");
  let tasks = $state<Task[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let selected = $state<Set<number>>(new Set());
  let confirmDelete = $state(false);
  let token = 0;
  let debounce: ReturnType<typeof setTimeout> | undefined;

  async function load() {
    const my = ++token;
    loading = true;
    try {
      const r = await api.listTasks({ text: applied.trim() || null, section, categoryId: null, archived: false, sort, descending: sort === "created" || sort === "priority" });
      if (my !== token) return;
      tasks = r;
      error = null;
      const ids = new Set(r.map((t) => t.id));
      selected = new Set([...selected].filter((id) => ids.has(id)));
    } catch (e) {
      if (my === token) error = e instanceof Error ? e.message : String(e);
    } finally {
      if (my === token) loading = false;
    }
  }

  $effect(() => { void applied; void section; void sort; void load(); });

  onMount(() => {
    const un = onChange((e) => { if (e.scopes.some((s) => s === "tasks" || s === "data" || s === "categories")) void load(); });
    return () => { clearTimeout(debounce); void un.then((f) => f()); };
  });

  function onText(v: string) {
    text = v;
    clearTimeout(debounce);
    debounce = setTimeout(() => (applied = v), 200);
  }

  const SECTIONS: Section[] = ["daily", "weekly", "monthly"];
  let groups = $derived(
    section ? [{ section, items: tasks }] : SECTIONS.map((s) => ({ section: s, items: tasks.filter((t) => t.section === s) })).filter((g) => g.items.length > 0),
  );

  let selTasks = $derived(tasks.filter((t) => selected.has(t.id)));
  let allChecked = $derived(tasks.length > 0 && tasks.every((t) => selected.has(t.id)));

  function toggle(id: number) {
    const s = new Set(selected);
    if (s.has(id)) s.delete(id); else s.add(id);
    selected = s;
  }

  let actionError = $state<string | null>(null);
  async function bulk(fn: (id: number) => Promise<void>) {
    actionError = null;
    try {
      for (const t of selTasks) await fn(t.id);
      selected = new Set();
    } catch (e) {
      actionError = e instanceof Error ? e.message : String(e);
    }
    await load();
  }
</script>

<section class="view view-tasks" aria-labelledby="tasks-title">
  <header class="view-head">
    <div class="view-titles">
      <h1 id="tasks-title">Active tasks</h1>
    </div>
    {#if tabs}{@render tabs()}{/if}
    <div class="toolbar">
      <label class="search-field small">
        <LineIcon name="search" size={14} />
        <span class="sr-only">Search tasks</span>
        <input type="search" placeholder="Search tasks" value={text} oninput={(e) => onText(e.currentTarget.value)} />
      </label>
      <div class="seg-control" role="radiogroup" aria-label="Section">
        <button type="button" role="radio" aria-checked={section === null} onclick={() => (section = null)}>All</button>
        {#each SECTIONS as s (s)}
          <button type="button" role="radio" aria-checked={section === s} onclick={() => (section = s)}>{SECTION_LABEL[s]}</button>
        {/each}
      </div>
      <label class="inline-field">Sort
        <select bind:value={sort}>
          <option value="manual">Manual order</option>
          <option value="alphabetical">Alphabetical</option>
          <option value="created">Newest first</option>
          <option value="priority">Priority</option>
        </select>
      </label>
    </div>
  </header>

  {#if selected.size > 0}
    <div class="bulk-bar" role="region" aria-label="Bulk actions">
      <span>{selected.size} selected</span>
      <button type="button" class="btn btn-sm" onclick={() => bulk((id) => api.archiveTask(id))}><LineIcon name="archive" size={14} /> Archive</button>
      {#if selTasks.some((t) => !t.paused)}
        <button type="button" class="btn btn-sm" onclick={() => bulk((id) => api.setTaskPaused(id, true))}><LineIcon name="pause" size={14} /> Pause</button>
      {/if}
      {#if selTasks.some((t) => t.paused)}
        <button type="button" class="btn btn-sm" onclick={() => bulk((id) => api.setTaskPaused(id, false))}><LineIcon name="play" size={14} /> Resume</button>
      {/if}
      <label class="inline-field">Priority
        <select value="" onchange={(e) => { const p = e.currentTarget.value as Priority; e.currentTarget.value = ""; if (p) void bulk((id) => api.setPriority(id, p)); }}>
          <option value="" disabled>Change…</option>
          {#each PRIORITY_ORDER as p (p)}<option value={p}>{PRIORITY_LABEL[p]}</option>{/each}
        </select>
      </label>
      <button type="button" class="btn btn-sm btn-danger-ghost" onclick={() => (confirmDelete = true)}><LineIcon name="trash" size={14} /> Delete</button>
      <button type="button" class="btn btn-sm btn-ghost" onclick={() => (selected = new Set())}>Clear selection</button>
    </div>
  {/if}
  {#if actionError}<p class="banner banner-error" role="alert">{actionError}</p>{/if}
  {#if error}<p class="banner banner-error" role="alert">Couldn’t load tasks: {error}</p>{/if}

  <div class="table-wrap" aria-busy={loading}>
    <table class="data-table">
      <thead>
        <tr>
          <th class="col-check"><input type="checkbox" aria-label="Select all tasks" checked={allChecked} disabled={tasks.length === 0}
            onchange={() => (selected = allChecked ? new Set() : new Set(tasks.map((t) => t.id)))} /></th>
          <th scope="col" class="col-title">Task</th>
          <th scope="col">Schedule</th>
          <th scope="col">Category</th>
          <th scope="col">Priority</th>
        </tr>
      </thead>
      {#each groups as g (g.section)}
        <tbody>
          {#if !section}
            <tr class="group-row"><th colspan="5" scope="colgroup">{SECTION_LABEL[g.section]} <span class="muted">{g.items.length}</span></th></tr>
          {/if}
          {#each g.items as t (t.id)}
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
            <tr class:selected={selected.has(t.id)} class:paused={t.paused} onclick={() => nav.openTask(t.id)}>
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
              <td class="col-check" onclick={(e) => e.stopPropagation()}>
                <input type="checkbox" aria-label={`Select ${t.title}`} checked={selected.has(t.id)} onchange={() => toggle(t.id)} />
              </td>
              <td class="col-title">
                <button type="button" class="cell-link" onclick={(e) => { e.stopPropagation(); nav.openTask(t.id); }}>{t.title}</button>
                {#if t.paused}<span class="tag">paused</span>{/if}
              </td>
              <td>{scheduleSummary(t.schedule)}</td>
              <td>{t.categoryName ?? "—"}</td>
              <td><span class={`prio prio-${t.priority}`}>{PRIORITY_LABEL[t.priority]}</span></td>
            </tr>
          {/each}
        </tbody>
      {:else}
        <tbody><tr class="empty-row"><td colspan="5">{loading ? "Loading…" : applied ? "No tasks match your search." : "No active tasks. Use “New task” to add one."}</td></tr></tbody>
      {/each}
    </table>
  </div>
</section>

{#if confirmDelete}
  <ConfirmDialog
    title={`Delete ${selected.size === 1 ? "task" : `${selected.size} tasks`} permanently?`}
    message="This permanently deletes the selected tasks and all of their history. This cannot be undone. To keep the history, archive them instead."
    confirmLabel="Delete permanently" danger
    oncancel={() => (confirmDelete = false)}
    onconfirm={async () => { await bulk((id) => api.deleteTask(id)); confirmDelete = false; }}
  />
{/if}
