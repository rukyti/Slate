<!-- "Coming up" on the Overview: today and the next six days, each with its schedule blocks
     and the open tasks due that day. A day heading opens that date in the calendar. -->
<script lang="ts">
  import type { UpcomingDay } from "./overview";
  import { formatBlockOn, formatTime } from "../../utils/format";
  import { eventColor } from "../schedule/scheduleModel";
  import { nav } from "./nav.svelte";

  let { days, later }: { days: UpcomingDay[]; later: number } = $props();
</script>

<ol class="cu-days">
  {#each days as d (d.date)}
    <li class="cu-day" class:empty={!d.tasks.length && !d.blocks.length}>
      <button type="button" class="cu-head" title="Open in calendar" onclick={() => { nav.date = d.date; nav.go("calendar"); }}>
        {d.label}{#if d.tasks.length}<span class="cu-count">{d.tasks.length}</span>{/if}
      </button>
      <ul>
        {#each d.blocks as b (`${b.date}-${b.start}-${b.label}`)}
          <li class="cu-block" style:--swatch={eventColor(b.color).swatch} style:--edge={eventColor(b.color).edge}>{formatBlockOn(b, d.date)}</li>
        {/each}
        {#each d.tasks as o (o.id)}
          <li class="cu-task" class:overdue={o.isOverdue}>
            <span class="cu-title">{o.title}</span>
            {#if o.hasDueTime}<span class="cu-time">{formatTime(o.effectiveDeadlineUtc)}</span>{/if}
          </li>
        {/each}
        {#if !d.tasks.length && !d.blocks.length}<li class="muted">Nothing due</li>{/if}
      </ul>
    </li>
  {/each}
</ol>
{#if later > 0}<p class="muted cu-later">{later} more due later. See Tasks.</p>{/if}
