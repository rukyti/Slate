<!--
  Completion heatmap: one square per day, columns are weeks (respecting the configured
  week start). Five flat tone levels (hairline outline, three tones, ink); days with
  nothing scheduled are neutral.
-->
<script lang="ts">
  import type { DayStat } from "../../types";
  import { formatDate, parseDate } from "../../utils/format";
  import { mondayIndex, weekdayHeaders } from "../../features/calendar/grid";
  import { HEAT_LEGEND, heatLevel, pct } from "./charts";

  let { days, weekStart = 0, label = "Completion heatmap" }: { days: DayStat[]; weekStart?: number; label?: string } = $props();

  const CELL = 11;
  const GAP = 3;
  const TOP = 14;
  const LEFT = 26;

  let offset = $derived(days.length ? (mondayIndex(parseDate(days[0].date)) - weekStart + 7) % 7 : 0);
  let cells = $derived(days.map((d, i) => {
    const pos = i + offset;
    return { d, col: Math.floor(pos / 7), row: pos % 7, level: heatLevel(d) };
  }));
  let cols = $derived(cells.length ? cells[cells.length - 1].col + 1 : 0);
  let width = $derived(LEFT + cols * (CELL + GAP));
  let height = TOP + 7 * (CELL + GAP);
  let months = $derived(cells.filter((c) => parseDate(c.d.date).getDate() === 1 && c.col < cols - 1)
    .map((c) => ({ col: c.col, name: parseDate(c.d.date).toLocaleDateString(undefined, { month: "short" }) })));
  let heads = $derived(weekdayHeaders(weekStart, "short"));

  function describe(d: DayStat): string {
    if (d.scheduled === 0) return `${formatDate(d.date, { weekday: true, year: true })}: nothing scheduled`;
    return `${formatDate(d.date, { weekday: true, year: true })}: ${d.completed} of ${d.scheduled} completed (${pct(d.rate)})${d.provisional ? ", so far" : ""}`;
  }
</script>

<figure class="chart chart-heatmap">
  <div class="heat-scroll">
    <svg {width} {height} viewBox={`0 0 ${width} ${height}`} role="img" aria-label={label}>
      <title>{label}</title>
      {#each months as m (m.col)}
        <text class="axis" x={LEFT + m.col * (CELL + GAP)} y="10">{m.name}</text>
      {/each}
      {#each [1, 3, 5] as r (r)}
        <text class="axis" x="0" y={TOP + r * (CELL + GAP) + CELL - 2}>{heads[r]}</text>
      {/each}
      {#each cells as c (c.d.date)}
        <rect
          class={`cell l${c.level}`} class:provisional={c.d.provisional} data-level={c.level}
          x={LEFT + c.col * (CELL + GAP)} y={TOP + c.row * (CELL + GAP)} width={CELL} height={CELL}
        ><title>{describe(c.d)}</title></rect>
      {/each}
    </svg>
  </div>
  <figcaption class="chart-legend heat-legend">
    {#each HEAT_LEGEND as l (l.level)}
      <span><i class={`sw cell-sw l${l.level}`}></i>{l.label}</span>
    {/each}
  </figcaption>
</figure>
