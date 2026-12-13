<!-- Compact month grid: day number plus a flat tone strip for the daily completion rate (overview). -->
<script lang="ts">
  import type { CalendarMonth, DayStat } from "../../types";
  import { buildMonthGrid, monthTitle, weekdayHeaders } from "../../features/calendar/grid";
  import { formatDate } from "../../utils/format";
  import { heatLevel, pct } from "./charts";

  let { month, weekStart = 0, onselect = undefined }: { month: CalendarMonth; weekStart?: number; onselect?: (date: string) => void } = $props();

  let byDate = $derived(new Map<string, DayStat>(month.days.map((d) => [d.date, d])));
  let weeks = $derived(buildMonthGrid(month.year, month.month, weekStart));
  let heads = $derived(weekdayHeaders(weekStart, "narrow"));

  function describe(date: string, d: DayStat | undefined) {
    const base = formatDate(date, { weekday: true });
    if (!d || d.scheduled === 0) return `${base}: nothing scheduled`;
    return `${base}: ${d.completed} of ${d.scheduled} completed (${pct(d.rate)})${d.provisional ? ", so far" : ""}`;
  }
</script>

<div class="monthrates">
  <div class="monthrates-title">{monthTitle(month.year, month.month)}</div>
  <div class="monthrates-grid" role="grid" aria-label={`Completion for ${monthTitle(month.year, month.month)}`}>
    <div role="row" class="mr-row">
      {#each heads as h, i (i)}<span role="columnheader" class="mr-head">{h}</span>{/each}
    </div>
    {#each weeks as w (w[0].date)}
      <div role="row" class="mr-row">
        {#each w as c (c.date)}
          {@const d = byDate.get(c.date)}
          {#if c.inMonth}
            <button
              type="button" role="gridcell" class={`mr-cell lv${d ? heatLevel(d) : 0}`} class:today={c.date === month.today}
              class:provisional={d?.provisional} title={describe(c.date, d)} aria-label={describe(c.date, d)}
              onclick={() => onselect?.(c.date)}
            ><span class="mr-num">{c.day}</span><span class={`mr-bar l${d ? heatLevel(d) : 0}`}></span></button>
          {:else}
            <span role="gridcell" class="mr-cell out" aria-hidden="true"></span>
          {/if}
        {/each}
      </div>
    {/each}
  </div>
</div>
