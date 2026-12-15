<!--
  Overview (Slate Retro, simpler pass): title with the range in pixel type, a 7 days /
  30 days / Year segmented control (other ranges in a small menu), "Coming up" (the next
  seven days), four stats separated by hairlines, a one-line summary of the rest, daily
  completion blocks, the 12-month heatmap and the "This month" grid.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { api, onChange } from "../../services/api";
  import type { CalendarMonth, Heatmap as HeatmapData, OverviewStats, StatsRange } from "../../types";
  import { settings } from "../../stores/settings.svelte";
  import { parseDate, toDateString } from "../../utils/format";
  import Heatmap from "../../components/charts/Heatmap.svelte";
  import MonthRates from "../../components/charts/MonthRates.svelte";
  import DailyStack from "./DailyStack.svelte";
  import ComingUp from "./ComingUp.svelte";
  import { OTHER_RANGES, RANGE_KEYS, STAT_INFO, addDays, alsoLine, lcdPct, rangeCaption, rangeForKey, upcomingDays, type RangeKey } from "./overview";
  import { nav } from "./nav.svelte";

  type Sel = RangeKey | (typeof OTHER_RANGES)[number]["value"];

  const today = toDateString(new Date());
  let sel = $state<Sel>("7d");
  let customFrom = $state(addDays(today, -13));
  let customTo = $state(today);

  let stats = $state<OverviewStats | null>(null);
  let heat = $state<HeatmapData | null>(null);
  let month = $state<CalendarMonth | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(true);
  let token = 0;
  let upcoming = $state<ReturnType<typeof upcomingDays> | null>(null);
  let upToken = 0;

  let weekStart = $derived(settings.value?.general.weekStart ?? 0);
  let customInvalid = $derived(sel === "custom" && (!customFrom || !customTo || customFrom > customTo));
  let isKey = $derived(RANGE_KEYS.some((r) => r.value === sel));

  function range(): StatsRange {
    if (sel === "7d" || sel === "30d" || sel === "90d" || sel === "year") return rangeForKey(sel, today);
    return sel === "custom" ? { preset: "custom", from: customFrom, to: customTo } : { preset: sel, from: null, to: null };
  }

  async function load(withHeatmap = true) {
    if (customInvalid) return;
    const my = ++token;
    loading = true;
    error = null;
    try {
      const s = await api.overviewStats(range());
      if (my !== token) return;
      stats = s;
      const end = parseDate(s.to);
      const [h, m] = await Promise.all([
        withHeatmap || !heat ? api.heatmap(365) : Promise.resolve(heat),
        api.calendarMonth(end.getFullYear(), end.getMonth() + 1),
      ]);
      if (my !== token) return;
      heat = h;
      month = m;
    } catch (e) {
      if (my === token) error = e instanceof Error ? e.message : String(e);
    } finally {
      if (my === token) loading = false;
    }
  }

  async function loadUpcoming() {
    const my = ++upToken;
    try {
      const [view, blocks] = await Promise.all([api.widgetView(), api.commitmentsBetween(today, addDays(today, 6))]);
      if (my === upToken) upcoming = upcomingDays(view, blocks, view.productivityDate);
    } catch {
      // The stats error banner covers a failing backend; this section just stays empty.
    }
  }

  $effect(() => {
    // Re-run when the range changes.
    void sel; void customFrom; void customTo;
    void load(false);
  });

  onMount(() => {
    void loadUpcoming();
    const un = onChange((e) => {
      if (e.scopes.some((s) => s === "occurrences" || s === "tasks" || s === "data" || s === "day" || s === "categories")) void load(true);
      if (e.scopes.some((s) => s === "occurrences" || s === "tasks" || s === "data" || s === "day" || s === "schedule")) void loadUpcoming();
    });
    return () => { void un.then((f) => f()); };
  });

  let prov = $derived(stats?.provisional ?? false);
  const days = (n: number) => (n === 1 ? "day" : "days");
</script>

<section class="view view-overview" aria-labelledby="ov-title">
  <header class="view-head">
    <div class="view-titles">
      <h1 id="ov-title">Overview</h1>
      {#if stats}<p class="view-caption lcd-dot">{rangeCaption(stats.from, stats.to)}</p>{/if}
    </div>
    <div class="range-filter">
      <label class="sr-only" for="ov-other">Other range</label>
      <select id="ov-other" class="quiet-select" class:on={!isKey} value={isKey ? "" : sel} title="Other range"
        onchange={(e) => { const v = e.currentTarget.value; if (v) sel = v as Sel; }}>
        <option value="" disabled>More…</option>
        {#each OTHER_RANGES as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
      </select>
      <div class="seg-keys" role="group" aria-label="Date range">
        {#each RANGE_KEYS as r (r.value)}
          <button type="button" aria-pressed={sel === r.value} onclick={() => (sel = r.value)}>{r.label}</button>
        {/each}
      </div>
    </div>
    {#if sel === "custom"}
      <div class="custom-range">
        <label class="inline-field">From <input type="date" bind:value={customFrom} max={customTo} /></label>
        <label class="inline-field">To <input type="date" bind:value={customTo} min={customFrom} /></label>
      </div>
    {/if}
  </header>

  {#if customInvalid}
    <p class="field-error" role="alert">Choose a start date on or before the end date.</p>
  {/if}
  {#if error}
    <p class="banner banner-error" role="alert">Couldn’t load statistics: {error}</p>
  {/if}

  {#if upcoming}
    <section class="ov-sec ov-first" aria-labelledby="ov-up">
      <div class="sec-head ruled"><h2 id="ov-up">Coming up</h2></div>
      <ComingUp days={upcoming.days} later={upcoming.later} />
    </section>
  {/if}

  {#if stats}
    <div class="stat-row" aria-busy={loading}>
      <div class="stat" class:provisional={prov} title={STAT_INFO.rate}>
        <div class="stat-label">Completion</div>
        <div class="stat-value lcd-dot">{lcdPct(stats.completionRate)}{#if prov}<span class="so-far">so far</span>{/if}</div>
      </div>
      <div class="stat" title={`${stats.completed} of ${stats.scheduled} scheduled. ${STAT_INFO.completed}`}>
        <div class="stat-label">Completed</div>
        <div class="stat-value lcd-dot">{stats.completed}</div>
      </div>
      <div class="stat" title={STAT_INFO.missed}>
        <div class="stat-label">Missed</div>
        <div class="stat-value lcd-dot">{stats.missed}</div>
      </div>
      <div class="stat" title={`${STAT_INFO.currentStreak} Best: ${stats.longestStreak} ${days(stats.longestStreak)}.`}>
        <div class="stat-label">Current streak</div>
        <div class="stat-value lcd-dot">{stats.currentStreak}<span class="stat-unit">{days(stats.currentStreak)}</span></div>
      </div>
    </div>
    <p class="stat-also">
      {alsoLine(stats)}{#if stats.overdueNow > 0}{` ${stats.overdueNow} overdue now.`}{/if}
    </p>

    <section class="ov-sec" aria-labelledby="ov-daily">
      <div class="sec-head">
        <h2 id="ov-daily">Daily completion</h2>
        <div class="pat-legend" aria-hidden="true">
          <span><i class="sw pat-completed"></i>Completed</span>
          <span><i class="sw pat-missed"></i>Missed</span>
          <span><i class="sw pat-skipped"></i>Skipped</span>
          <span><i class="sw pat-pending"></i>Open</span>
        </div>
      </div>
      {#if stats.daily.some((d) => d.scheduled > 0)}
        <DailyStack days={stats.daily} {today} />
      {:else}
        <p class="muted">Nothing was scheduled in this range yet. Ticked, missed and skipped tasks show up here day by day.</p>
      {/if}
    </section>

    <section class="ov-sec" aria-labelledby="ov-heat">
      <div class="sec-head ruled"><h2 id="ov-heat">Last 12 months</h2></div>
      {#if heat}<Heatmap days={heat.days} {weekStart} />{/if}
    </section>

    <section class="ov-sec" aria-labelledby="ov-month">
      <div class="sec-head ruled"><h2 id="ov-month">This month</h2></div>
      {#if month}
        <MonthRates {month} {weekStart} onselect={(d) => { nav.date = d; nav.go("calendar"); }} />
      {/if}
    </section>
  {:else if loading}
    <p class="muted loading-line">Loading…</p>
  {/if}
</section>
