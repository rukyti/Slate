<!--
  Daily completion as stacked flat blocks: ink = completed, mid tone = missed, light tone =
  skipped, dashed outline = open. Small counts draw one block per occurrence; larger counts scale.
  Long ranges are grouped into weeks or months. A data table mirrors it for screen readers.
-->
<script lang="ts">
  import type { DayStat } from "../../types";
  import { chartBuckets, describeBucket } from "./overview";

  let { days, today, label = "Daily completion" }: { days: DayStat[]; today: string; label?: string } = $props();

  const HEIGHT = 144;
  const BLOCK = 14;
  const GAP = 2;
  const KINDS = ["completed", "missed", "skipped", "pending"] as const;

  let grouped = $derived(chartBuckets(days, today));
  let max = $derived(Math.max(0, ...grouped.buckets.map((b) => b.completed + b.missed + b.skipped + b.pending)));
  let units = $derived(max > 0 && max * (BLOCK + GAP) <= HEIGHT);
  let labelEvery = $derived(grouped.buckets.length <= 14 ? 1 : Math.ceil(grouped.buckets.length / 10));

  function segs(b: (typeof grouped.buckets)[number]) {
    return KINDS.map((k) => ({ kind: k, value: b[k] })).filter((s) => s.value > 0);
  }
  function blocks(n: number) { return Array.from({ length: n }, (_, i) => i); }
</script>

<figure class="chart daily-stack" class:dense={grouped.buckets.length > 14}>
  {#if grouped.buckets.length === 0}
    <p class="chart-empty">No days in this range.</p>
  {:else}
    <div class="ds-plot" role="img" aria-label={label} style:height={`${HEIGHT + 4}px`} style:grid-template-columns={`repeat(${grouped.buckets.length}, minmax(0, 1fr))`}>
      {#each grouped.buckets as b (b.key)}
        <div class="ds-col" class:provisional={b.provisional} title={describeBucket(b)}>
          {#each segs(b) as s (s.kind)}
            {#if units}
              {#each blocks(s.value) as i (i)}<span class={`ds-blk pat-${s.kind}`}></span>{/each}
            {:else}
              <span class={`ds-blk pat-${s.kind}`} style:height={`${Math.max(2, (s.value / max) * HEIGHT - GAP)}px`}></span>
            {/if}
          {/each}
        </div>
      {/each}
    </div>
    <div class="ds-labels" aria-hidden="true" style:grid-template-columns={`repeat(${grouped.buckets.length}, minmax(0, 1fr))`}>
      {#each grouped.buckets as b, i (b.key)}
        <span><b class:current={b.current}>{b.current && grouped.unit === "day" ? "Today" : i % labelEvery === 0 || b.current ? b.label : ""}</b></span>
      {/each}
    </div>
    <table class="sr-only">
      <caption>{label}</caption>
      <thead><tr><th>{grouped.unit === "day" ? "Date" : grouped.unit === "week" ? "Week" : "Month"}</th><th>Scheduled</th><th>Completed</th><th>Missed</th><th>Skipped</th><th>Open</th></tr></thead>
      <tbody>
        {#each grouped.buckets as b (b.key)}
          <tr><td>{b.title}{b.provisional ? " (so far)" : ""}</td><td>{b.scheduled}</td><td>{b.completed}</td><td>{b.missed}</td><td>{b.skipped}</td><td>{b.pending}</td></tr>
        {/each}
      </tbody>
    </table>
  {/if}
</figure>
