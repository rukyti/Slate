<!-- Month calendar with per-day completion indicator and a day detail pane. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { api, onChange } from "../../services/api";
  import type { CalendarMonth, DayDetail, DayStat, Occurrence } from "../../types";
  import { settings } from "../../stores/settings.svelte";
  import { formatBlockOn, formatDate, formatLongDate, parseDate, toDateString } from "../../utils/format";
  import LineIcon from "../../components/LineIcon.svelte";
  import { pct } from "../../components/charts/charts";
  import StatusPill from "../history/StatusPill.svelte";
  import { addMonths, buildMonthGrid, monthTitle, weekdayHeaders } from "./grid";
  import { nav } from "../dashboard/nav.svelte";

  const initial = nav.date ? parseDate(nav.date) : new Date();
  let year = $state(initial.getFullYear());
  let month = $state(initial.getMonth() + 1);
  let selected = $state<string>(nav.date ?? toDateString(new Date()));
  let data = $state<CalendarMonth | null>(null);
  let detail = $state<DayDetail | null>(null);
  let error = $state<string | null>(null);
  let commitDates = $state<Set<string>>(new Set());
  let monthToken = 0, dayToken = 0, commitToken = 0;

  let weekStart = $derived(settings.value?.general.weekStart ?? 0);
  let resetTime = $derived(settings.value?.general.dailyResetTime ?? "00:00");
  let weeks = $derived(buildMonthGrid(year, month, weekStart));
  let heads = $derived(weekdayHeaders(weekStart, "short"));
  let byDate = $derived(new Map<string, DayStat>((data?.days ?? []).map((d) => [d.date, d])));
  let today = $derived(data?.today ?? toDateString(new Date()));

  async function loadMonth() {
    const my = ++monthToken;
    try {
      const m = await api.calendarMonth(year, month);
      if (my === monthToken) { data = m; error = null; }
    } catch (e) {
      if (my === monthToken) error = e instanceof Error ? e.message : String(e);
    }
  }
  async function loadDay() {
    const my = ++dayToken;
    try {
      const d = await api.dayDetail(selected);
      if (my === dayToken) detail = d;
    } catch (e) {
      if (my === dayToken) error = e instanceof Error ? e.message : String(e);
    }
  }

  function nextDate(d: string): string {
    const x = parseDate(d);
    x.setDate(x.getDate() + 1);
    return toDateString(x);
  }

  // Days with schedule commitments (one call per visible grid; the schedule is advisory, so errors are ignored).
  async function loadCommitments(from: string, to: string) {
    const my = ++commitToken;
    try {
      const blocks = await api.commitmentsBetween(from, to);
      // An overnight event also marks the next day (where it ends), e.g. Sun 20:00-Mon 09:00.
      if (my === commitToken) commitDates = new Set((blocks ?? []).flatMap((b) => (b.end <= b.start && b.end !== "00:00" ? [b.date, nextDate(b.date)] : [b.date])));
    } catch {
      if (my === commitToken) commitDates = new Set();
    }
  }
  let gridRange = $derived(`${weeks[0][0].date}|${weeks[weeks.length - 1][6].date}`);

  $effect(() => { void year; void month; void loadMonth(); });
  $effect(() => { const [from, to] = gridRange.split("|"); void loadCommitments(from, to); });
  $effect(() => { void selected; void loadDay(); });

  // External navigation (e.g. NAVIGATE_EVENT with a date, or the overview month chart).
  $effect(() => {
    const d = nav.date;
    if (d) {
      const p = parseDate(d);
      year = p.getFullYear();
      month = p.getMonth() + 1;
      selected = d;
      nav.date = null;
    }
  });

  onMount(() => {
    const un = onChange((e) => {
      if (e.scopes.some((s) => s === "occurrences" || s === "tasks" || s === "data" || s === "day")) { void loadMonth(); void loadDay(); }
      if (e.scopes.some((s) => s === "schedule" || s === "data")) {
        const [from, to] = gridRange.split("|");
        void loadCommitments(from, to);
        void loadDay();
      }
    });
    return () => { void un.then((f) => f()); };
  });

  function shift(delta: number) {
    const n = addMonths(year, month, delta);
    year = n.year;
    month = n.month;
  }
  function goToday() {
    const t = new Date();
    year = t.getFullYear();
    month = t.getMonth() + 1;
    selected = data?.today ?? toDateString(t);
  }
  function select(date: string) {
    selected = date;
    const p = parseDate(date);
    if (p.getMonth() + 1 !== month || p.getFullYear() !== year) { year = p.getFullYear(); month = p.getMonth() + 1; }
  }

  let gridEl: HTMLDivElement;
  function onGridKey(e: KeyboardEvent) {
    const step: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 };
    if (!(e.key in step)) return;
    e.preventDefault();
    const d = parseDate(selected);
    d.setDate(d.getDate() + step[e.key]);
    select(toDateString(d));
    queueMicrotask(() => gridEl?.querySelector<HTMLButtonElement>(`[data-date="${selected}"]`)?.focus());
  }

  /** SVG ring dash for a rate (circumference of r=7 ≈ 43.98). */
  const C = 2 * Math.PI * 7;
  function ringDash(rate: number) { return `${(C * rate) / 100} ${C}`; }

  function describe(date: string, d: DayStat | undefined): string {
    const base = formatLongDate(date);
    const busy = commitDates.has(date) ? ", has commitments" : "";
    if (!d || d.scheduled === 0) return `${base}, nothing scheduled${busy}`;
    const missed = d.missed ? `, ${d.missed} missed` : "";
    return `${base}, ${d.completed} of ${d.scheduled} completed${missed}${d.provisional ? ", so far" : ""}${busy}`;
  }

  let lists = $derived.by(() => {
    const occ = detail?.occurrences ?? [];
    const by = (f: (o: Occurrence) => boolean) => occ.filter(f);
    return [
      { key: "scheduled", title: "Scheduled", items: by((o) => o.state === "pending" || o.state === "overdue") },
      { key: "completed", title: "Completed", items: by((o) => o.state === "completed") },
      { key: "missed", title: "Missed", items: by((o) => o.state === "missed") },
      { key: "skipped", title: "Skipped", items: by((o) => o.state === "skipped") },
      { key: "delayed", title: "Delayed", items: by((o) => o.state === "delayed" || (o.delayCount > 0 && o.state !== "completed")) },
    ];
  });
  let fromOtherDays = $derived((detail?.completedThatDay ?? []).filter((o) => o.scheduledDate !== selected));
</script>

<section class="view view-calendar" aria-labelledby="cal-title">
  <header class="view-head">
    <h1 id="cal-title">Calendar</h1>
    <div class="toolbar cal-nav">
      <button type="button" class="icon-btn" aria-label="Previous year" onclick={() => shift(-12)}><LineIcon name="chevronLeft" size={16} /><LineIcon name="chevronLeft" size={16} /></button>
      <button type="button" class="icon-btn" aria-label="Previous month" onclick={() => shift(-1)}><LineIcon name="chevronLeft" size={16} /></button>
      <span class="cal-month" aria-live="polite">{monthTitle(year, month)}</span>
      <button type="button" class="icon-btn" aria-label="Next month" onclick={() => shift(1)}><LineIcon name="chevronRight" size={16} /></button>
      <button type="button" class="icon-btn" aria-label="Next year" onclick={() => shift(12)}><LineIcon name="chevronRight" size={16} /><LineIcon name="chevronRight" size={16} /></button>
      <button type="button" class="btn btn-sm" onclick={goToday}>Today</button>
    </div>
  </header>
  <p class="muted view-sub">Days follow your daily reset time ({resetTime}): work done before it counts for the previous day.</p>
  {#if error}<p class="banner banner-error" role="alert">{error}</p>{/if}

  <div class="cal-layout">
    <div class="cal-grid" role="grid" aria-label={monthTitle(year, month)} bind:this={gridEl} tabindex="-1" onkeydown={onGridKey}>
      <div class="cal-row cal-heads" role="row">
        {#each heads as h, i (i)}<span role="columnheader" class="cal-head">{h}</span>{/each}
      </div>
      {#each weeks as w (w[0].date)}
        <div class="cal-row" role="row">
          {#each w as c (c.date)}
            {@const d = byDate.get(c.date)}
            <button
              type="button" role="gridcell" class="cal-cell" data-date={c.date}
              class:out={!c.inMonth} class:today={c.date === today} aria-selected={c.date === selected}
              class:provisional={d?.provisional}
              tabindex={c.date === selected ? 0 : -1}
              aria-label={describe(c.date, d)} onclick={() => select(c.date)}
            >
              <span class="cal-day">{c.day}</span>
              {#if commitDates.has(c.date)}<span class="cal-commit" aria-hidden="true" title="Has commitments"></span>{/if}
              {#if d && d.scheduled > 0}
                <svg class="cal-ring" width="18" height="18" viewBox="0 0 18 18" aria-hidden="true">
                  <circle class="ring-bg" cx="9" cy="9" r="7" />
                  {#if (d.rate ?? 0) > 0}<circle class="ring-fg" cx="9" cy="9" r="7" stroke-dasharray={ringDash(d.rate ?? 0)} transform="rotate(-90 9 9)" />{/if}
                </svg>
                {#if d.missed > 0}<span class="cal-missed" aria-hidden="true"></span>{/if}
              {/if}
            </button>
          {/each}
        </div>
      {/each}
    </div>

    <section class="cal-day-detail panel" aria-labelledby="day-title">
      <h2 id="day-title">{formatLongDate(selected)}</h2>
      {#if detail && detail.date === selected}
        {@const s = detail.stat}
        <p class="day-summary">
          {#if s.scheduled === 0}Nothing scheduled.{:else}
            <strong>{pct(s.rate)}</strong> completed · {s.completed} of {s.scheduled}{s.provisional ? " so far" : ""}
          {/if}
        </p>
        {#if detail.commitments?.length}
          <h3>Schedule <span class="muted">{detail.commitments.length}</span></h3>
          <ul class="day-list day-commitments">
            {#each detail.commitments as b, i (i)}
              <li><span>{formatBlockOn(b, detail.date)}</span>{#if b.date < detail.date}<span class="muted small">(from the day before)</span>{:else if b.end <= b.start}<span class="muted small">(ends next day)</span>{/if}</li>
            {/each}
          </ul>
        {/if}
        {#each lists as l (l.key)}
          {#if l.items.length}
            <h3>{l.title} <span class="muted">{l.items.length}</span></h3>
            <ul class="day-list">
              {#each l.items as o (o.id)}
                <li><button type="button" class="link-row" onclick={() => nav.openTask(o.taskId)}><span>{o.title}</span> <StatusPill occ={o} /></button></li>
              {/each}
            </ul>
          {/if}
        {/each}
        {#if fromOtherDays.length}
          <h3>Also completed this day</h3>
          <ul class="day-list">
            {#each fromOtherDays as o (o.id)}
              <li><button type="button" class="link-row" onclick={() => nav.openTask(o.taskId)}><span>{o.title}</span> <span class="muted small">(scheduled {formatDate(o.scheduledDate, { weekday: true })})</span></button></li>
            {/each}
          </ul>
        {/if}
      {:else}
        <p class="muted">Loading…</p>
      {/if}
      <button type="button" class="btn btn-sm" onclick={() => nav.openEditor({ mode: "create", initialDate: selected })}><LineIcon name="plus" size={14} /> Add task for this day</button>
    </section>
  </div>
</section>
