<!--
  History (and global search results), simpler pass: a text filter and status chips with
  counts, then records grouped by day under a bold heading with a hairline ("3 of 7 done").
  Each row: status icon + label, task, a muted note and the time in pixel type, plus a
  per-row correction menu. Range, period, category, priority, dates and sort live behind a
  small "Filters" button. Paging is "Newer / Older" at the bottom.
-->
<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { api, onChange } from "../../services/api";
  import type { Category, LibrarySort, Occurrence, Outcome, Page, StatusFilter } from "../../types";
  import { formatDate, formatTime, parseDate, toDateString } from "../../utils/format";
  import Menu, { type MenuItem } from "../../components/master/Menu.svelte";
  import PixelIcon from "../dashboard/PixelIcon.svelte";
  import StatusPill from "./StatusPill.svelte";
  import { FREQUENCY_LABEL, OUTCOME_LABEL, PRIORITY_LABEL, PRIORITY_ORDER } from "./labels";
  import {
    HISTORY_CHIPS, HISTORY_RANGES, PAGE_SIZE, activeFilterCount, buildLibraryQuery, defaultSort, emptyFilters, groupByDay,
    historyNote, historyRangeFrom, pageCount, pageLabel, type HistoryRange, type LibraryFilters, type SortState,
  } from "./library";
  import { nav, type HistoryStatus } from "../dashboard/nav.svelte";

  let {
    status, title, text = undefined, chips = false, onstatus = undefined, before = undefined,
  }: {
    status: StatusFilter | null; title: string; text?: string; chips?: boolean; onstatus?: (s: HistoryStatus) => void;
    /** Extra results shown above the records (the global search puts matching notes here). */
    before?: Snippet;
  } = $props();

  const today = toDateString(new Date());
  let filters = $state<LibraryFilters>(emptyFilters());
  let textInput = $state("");
  let sort = $state<SortState>(defaultSort(null));
  let page = $state(0);
  // svelte-ignore state_referenced_locally
  let range = $state<HistoryRange>(text !== undefined ? "all" : "7d");
  let result = $state<Page | null>(null);
  let counts = $state<Record<string, number>>({});
  let error = $state<string | null>(null);
  let loading = $state(false);
  let categories = $state<Category[]>([]);
  let showFilters = $state(false);
  let selected = $state<Set<number>>(new Set());
  let actionError = $state<string | null>(null);
  let token = 0;
  let countToken = 0;
  let debounce: ReturnType<typeof setTimeout> | undefined;

  // Reset paging, sort and selection when the status changes (filters stay for chips).
  let lastStatus: StatusFilter | null | undefined;
  $effect.pre(() => {
    if (status !== lastStatus) {
      const first = lastStatus === undefined;
      lastStatus = status;
      if (first || !chips) { filters = emptyFilters(text ?? ""); textInput = text ?? ""; }
      sort = defaultSort(status);
      page = 0;
      selected = new Set();
    }
  });

  // Global search text drives the text filter in the search view.
  $effect.pre(() => {
    if (text !== undefined && text !== filters.text) {
      filters.text = text;
      textInput = text;
      page = 0;
    }
  });

  /** Filters with the range key applied (an explicit "Scheduled from" date wins). */
  let effective = $derived<LibraryFilters>({ ...filters, scheduledFrom: filters.scheduledFrom || historyRangeFrom(range, today) });
  let query = $derived(buildLibraryQuery(status, effective, sort, page, PAGE_SIZE));

  async function load() {
    const my = ++token;
    loading = true;
    try {
      const r = await api.queryLibrary(query);
      if (my !== token) return;
      result = r;
      error = null;
      const ids = new Set(r.items.map((o) => o.id));
      selected = new Set([...selected].filter((id) => ids.has(id)));
    } catch (e) {
      if (my === token) error = e instanceof Error ? e.message : String(e);
    } finally {
      if (my === token) loading = false;
    }
  }

  /** Chip counts: one single-row query per status with the same filters. */
  async function loadCounts(f: LibraryFilters) {
    if (!chips) return;
    const my = ++countToken;
    try {
      const totals = await Promise.all(HISTORY_CHIPS.map((c) =>
        api.queryLibrary(buildLibraryQuery(c.value, f, { key: null, descending: true }, 0, 1)).then((p) => p.total)));
      if (my !== countToken) return;
      counts = Object.fromEntries(HISTORY_CHIPS.map((c, i) => [c.value ?? "all", totals[i]]));
    } catch { /* chips show no counts */ }
  }

  $effect(() => { void query; void load(); });
  $effect(() => { void loadCounts({ ...effective }); });

  onMount(() => {
    api.listCategories().then((c) => (categories = c)).catch(() => {});
    const un = onChange((e) => {
      if (e.scopes.some((s) => s === "occurrences" || s === "tasks" || s === "data" || s === "day")) { void load(); void loadCounts({ ...effective }); }
      if (e.scopes.includes("categories")) api.listCategories().then((c) => (categories = c)).catch(() => {});
    });
    return () => { clearTimeout(debounce); void un.then((f) => f()); };
  });

  function onText(v: string) {
    textInput = v;
    clearTimeout(debounce);
    debounce = setTimeout(() => { filters.text = v; page = 0; if (text !== undefined) nav.search = v; }, 250);
  }

  function setFilter<K extends keyof LibraryFilters>(k: K, v: LibraryFilters[K]) {
    filters[k] = v;
    page = 0;
  }

  function clearFilters() {
    filters = { ...emptyFilters(filters.text), frequency: filters.frequency };
    page = 0;
  }

  function setRange(r: HistoryRange) { range = r; page = 0; }

  async function correct(ids: number[], outcome: Outcome) {
    actionError = null;
    try {
      for (const id of ids) await api.correctOccurrence(id, outcome);
      selected = new Set();
      await load();
    } catch (e) {
      actionError = e instanceof Error ? e.message : String(e);
    }
  }

  const OUTCOMES: Outcome[] = ["completed", "missed", "skipped", "pending"];
  function correctItems(o: Occurrence): MenuItem[] {
    return OUTCOMES.filter((x) => x !== o.outcome).map((x) => ({ label: `Mark ${OUTCOME_LABEL[x].toLowerCase()}`, onselect: () => correct([o.id], x) }));
  }
  let bulkItems = $derived<MenuItem[]>(OUTCOMES.map((x) => ({ label: `Mark ${OUTCOME_LABEL[x].toLowerCase()}`, onselect: () => correct([...selected], x) })));

  let items = $derived(result?.items ?? []);
  let allChecked = $derived(items.length > 0 && items.every((o) => selected.has(o.id)));
  let filtersOn = $derived(activeFilterCount(filters) + (range !== (text !== undefined ? "all" : "7d") ? 1 : 0));
  let grouped = $derived(sort.key === "scheduled");
  let groups = $derived(grouped ? groupByDay(items) : [{ date: "", items, done: 0 }]);

  function toggle(id: number) {
    const s = new Set(selected);
    if (s.has(id)) s.delete(id); else s.add(id);
    selected = s;
  }
  function toggleAll() { selected = allChecked ? new Set() : new Set(items.map((o) => o.id)); }

  let filterCount = $derived(activeFilterCount(filters));

  const weekday = (d: Date) => d.toLocaleDateString(undefined, { weekday: "short" });

  /** Right-hand time: completion time, the deadline time (or weekday for weekly/monthly), "–" otherwise. */
  function timeText(o: Occurrence): string {
    if (o.state === "completed" && o.completedUtc) {
      const d = new Date(o.completedUtc);
      return toDateString(d) === o.scheduledDate ? formatTime(d) : `${weekday(d)} ${formatTime(d)}`;
    }
    if (o.state === "skipped" || o.state === "cancelled") return "–";
    if (o.hasDueTime) {
      const d = new Date(o.effectiveDeadlineUtc);
      return toDateString(d) === o.scheduledDate || o.frequency === "daily" ? formatTime(d) : `${weekday(d)} ${formatTime(d)}`;
    }
    return o.frequency === "daily" ? "–" : weekday(parseDate(o.periodEnd));
  }

  /** Muted note: where a delayed task moved from, the period for non-daily tasks, reasons and flags. */
  function rowNote(o: Occurrence): string {
    const parts: string[] = [];
    if (o.state === "delayed" && o.originalDeadlineUtc !== o.effectiveDeadlineUtc) {
      const d = new Date(o.originalDeadlineUtc);
      parts.push(`moved from ${weekday(d)} ${formatTime(d)}`);
    }
    if (o.frequency !== "daily") parts.push(FREQUENCY_LABEL[o.frequency].toLowerCase());
    const extra = historyNote(o.state === "delayed" ? { ...o, delayCount: 0 } : o);
    if (extra) parts.push(extra);
    return parts.join(" · ");
  }

  /** "Today, Saturday 12 Dec" / "Friday 11 Dec". */
  function dayHeading(date: string): string {
    const d = parseDate(date);
    const base = `${d.toLocaleDateString(undefined, { weekday: "long" })} ${formatDate(d, { year: d.getFullYear() !== new Date().getFullYear() })}`;
    return date === today ? `Today, ${base}` : base;
  }

  let caption = $derived.by(() => {
    if (!result) return "";
    const n = `${result.total} ${result.total === 1 ? "entry" : "entries"}`;
    if (!filters.scheduledFrom && !filters.scheduledTo) {
      if (range === "7d") return `${n} in the last 7 days`;
      if (range === "30d") return `${n} in the last 30 days`;
      return `${n} in total`;
    }
    const from = effective.scheduledFrom;
    const to = filters.scheduledTo || today;
    return from ? `${n} from ${formatDate(from, { weekday: true })} to ${formatDate(to, { weekday: true, year: true })}` : `${n} up to ${formatDate(to, { weekday: true, year: true })}`;
  });
  let dateSortDesc = $derived(sort.descending && (sort.key === "scheduled" || sort.key === "completed" || sort.key === "deadline" || sort.key === "created"));
  let pages = $derived(result ? pageCount(result.total, result.pageSize) : 1);
</script>

<section class="view view-library" aria-labelledby="lib-title">
  <header class="view-head">
    <div class="view-titles">
      <h1 id="lib-title">{title}</h1>
      {#if result}<p class="view-sub">{caption}</p>{/if}
    </div>
  </header>

  <div class="toolbar hist-toolbar">
    <label class="search-field small">
      <PixelIcon name="search" />
      <span class="sr-only">Filter by text</span>
      <input type="search" placeholder="Filter by task" value={textInput} oninput={(e) => onText(e.currentTarget.value)} />
    </label>
    {#if chips}
      <div class="chips" role="radiogroup" aria-label="Status">
        {#each HISTORY_CHIPS as c (c.label)}
          {@const n = counts[c.value ?? "all"]}
          <button type="button" role="radio" class="chip" aria-checked={status === c.value}
            aria-label={n != null ? `${c.label} ${n}` : c.label} onclick={() => onstatus?.(c.value)}>
            <span>{c.label}</span>{#if n != null}<span class="chip-n lcd-dot">{n}</span>{/if}
          </button>
        {/each}
      </div>
    {/if}
    <span class="toolbar-space"></span>
    <button type="button" class="text-btn" aria-expanded={showFilters} aria-controls="lib-filters" onclick={() => (showFilters = !showFilters)}>
      Filters{filtersOn ? ` (${filtersOn})` : ""}<PixelIcon name="chevronDown" />
    </button>
  </div>

  {#if showFilters}
    <div class="filter-bar" id="lib-filters" role="group" aria-label="Filters">
      <div class="seg-keys" role="group" aria-label="Date range">
        {#each HISTORY_RANGES as r (r.value)}
          <button type="button" aria-pressed={range === r.value} onclick={() => setRange(r.value)}>{r.label}</button>
        {/each}
      </div>
      <label class="inline-field">Period
        <select value={filters.frequency ?? ""} onchange={(e) => setFilter("frequency", (e.currentTarget.value || null) as LibraryFilters["frequency"])}>
          <option value="">All</option>
          {#each Object.entries(FREQUENCY_LABEL) as [v, l] (v)}<option value={v}>{l}</option>{/each}
        </select>
      </label>
      <label class="inline-field">Category
        <select value={filters.categoryId ?? ""} onchange={(e) => setFilter("categoryId", e.currentTarget.value === "" ? null : Number(e.currentTarget.value))}>
          <option value="">Any</option>
          {#each categories as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
        </select>
      </label>
      <label class="inline-field">Priority
        <select value={filters.priority ?? ""} onchange={(e) => setFilter("priority", (e.currentTarget.value || null) as LibraryFilters["priority"])}>
          <option value="">Any</option>
          {#each PRIORITY_ORDER as p (p)}<option value={p}>{PRIORITY_LABEL[p]}</option>{/each}
        </select>
      </label>
      <fieldset class="range-set">
        <legend>Scheduled</legend>
        <input type="date" aria-label="Scheduled from" value={filters.scheduledFrom} onchange={(e) => setFilter("scheduledFrom", e.currentTarget.value)} />
        <span aria-hidden="true">–</span>
        <input type="date" aria-label="Scheduled to" value={filters.scheduledTo} onchange={(e) => setFilter("scheduledTo", e.currentTarget.value)} />
      </fieldset>
      <fieldset class="range-set">
        <legend>Completed</legend>
        <input type="date" aria-label="Completed from" value={filters.completedFrom} onchange={(e) => setFilter("completedFrom", e.currentTarget.value)} />
        <span aria-hidden="true">–</span>
        <input type="date" aria-label="Completed to" value={filters.completedTo} onchange={(e) => setFilter("completedTo", e.currentTarget.value)} />
      </fieldset>
      <span class="sort-set">
        <label class="inline-field">Sort
          <select value={sort.key ?? "scheduled"} onchange={(e) => { sort = { key: e.currentTarget.value as LibrarySort, descending: sort.descending }; page = 0; }}>
            <option value="scheduled">Scheduled date</option>
            <option value="created">Created</option>
            <option value="completed">Completion date</option>
            <option value="deadline">Deadline</option>
            <option value="priority">Priority</option>
            <option value="alphabetical">Alphabetical</option>
            <option value="delays">Number of delays</option>
            <option value="manual">Manual order</option>
          </select>
        </label>
        <button type="button" class="btn btn-sm" onclick={() => { sort = { ...sort, descending: !sort.descending }; page = 0; }}
          aria-label={sort.descending ? "Sorted descending; switch to ascending" : "Sorted ascending; switch to descending"}>
          {sort.descending ? "Desc" : "Asc"}
        </button>
      </span>
      <button type="button" class="text-btn" onclick={clearFilters} disabled={filterCount === 0}>Clear filters</button>
    </div>
  {/if}

  {#if selected.size > 0}
    <div class="bulk-bar" role="region" aria-label="Bulk actions">
      <label class="inline-field"><input type="checkbox" aria-label="Select all on this page" checked={allChecked} onchange={toggleAll} /> {selected.size} selected</label>
      <Menu label="Correct selected records" heading="Correct record" items={bulkItems} btnClass="btn btn-sm" />
      <button type="button" class="text-btn" onclick={() => (selected = new Set())}>Clear selection</button>
    </div>
  {/if}
  {#if actionError}<p class="banner banner-error" role="alert">{actionError}</p>{/if}
  {#if error}<p class="banner banner-error" role="alert">Couldn’t load records: {error}</p>{/if}

  {#if before}{@render before()}{/if}

  <div class="hist-list" class:has-selection={selected.size > 0} aria-busy={loading}>
    {#each groups as g (g.date || "all")}
      <section class="hist-day" aria-label={grouped ? dayHeading(g.date) : undefined}>
        {#if grouped}
          <h2 class="hist-day-head"><span>{dayHeading(g.date)}</span><span class="hist-day-done">{g.done} of {g.items.length} done</span></h2>
        {/if}
        <ul class="hist-rows">
          {#each g.items as o (o.id)}
            {@const note = rowNote(o)}
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
            <li class="hist-row" class:selected={selected.has(o.id)} onclick={() => nav.openTask(o.taskId)}>
              <input type="checkbox" class="row-check" aria-label={`Select ${o.title}`} checked={selected.has(o.id)}
                onclick={(e) => e.stopPropagation()} onchange={() => toggle(o.id)} />
              <span class="hist-status"><StatusPill occ={o} /></span>
              <button type="button" class="cell-link hist-title" onclick={(e) => { e.stopPropagation(); nav.openTask(o.taskId); }}>{o.title}</button>
              {#if note}<span class="hist-note">{note}</span>{/if}
              <span class="hist-time lcd-dot">{timeText(o)}</span>
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
              <span class="hist-act" onclick={(e) => e.stopPropagation()}>
                <Menu label={`Correct record for ${o.title}`} heading="Correct record" items={correctItems(o)} btnClass="icon-btn">
                  {#snippet button()}<PixelIcon name="more" />{/snippet}
                </Menu>
              </span>
            </li>
          {/each}
        </ul>
      </section>
    {:else}
      <p class="hist-empty">{loading ? "Loading…" : "No matching records."}</p>
    {/each}
  </div>

  {#if result && result.total > 0}
    <nav class="pager" aria-label="Pagination">
      <span class="pager-label"><span aria-live="polite">{pageLabel(result.page, result.pageSize, result.total)}</span>{#if pages > 1}<span class="pager-page"> · page {page + 1} of {pages}</span>{/if}</span>
      <span class="pager-btns">
        <button type="button" class="text-btn" disabled={page === 0} onclick={() => (page = page - 1)}><PixelIcon name="chevronLeft" />{dateSortDesc ? "Newer" : "Previous"}</button>
        <button type="button" class="text-btn" disabled={page + 1 >= pages} onclick={() => (page = page + 1)}>{dateSortDesc ? "Older" : "Next"}<PixelIcon name="chevronRight" /></button>
      </span>
    </nav>
  {/if}
</section>
