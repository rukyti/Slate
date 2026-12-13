<!--
  Occurrence status in the LCD style: pixel icon + label. Missed is inverted (solid),
  delayed and overdue are outlined, open uses the empty-circle icon.
-->
<script lang="ts">
  import type { Occurrence, OccurrenceState } from "../../types";
  import PixelIcon from "../dashboard/PixelIcon.svelte";
  import type { PixelIconName } from "../dashboard/pixelIcons";
  import { STATE_LABEL } from "./labels";
  let { occ }: { occ: Occurrence } = $props();

  const ICON: Record<OccurrenceState, PixelIconName> = {
    pending: "open", overdue: "overdue", delayed: "delayed", completed: "completed", skipped: "skipped", missed: "missed", cancelled: "close",
  };
  let label = $derived(occ.state === "pending" ? "Open" : STATE_LABEL[occ.state]);
</script>

<span class={`pill pill-${occ.state}`}><PixelIcon name={ICON[occ.state]} />{label}{#if occ.state === "completed" && occ.completedLate}<span class="pill-note"> · late</span>{/if}</span>
{#if occ.delayCount > 0 && occ.state !== "delayed"}<span class="pill pill-delayed-count" title={`Delayed ${occ.delayCount}×`}>{occ.delayCount}× delayed</span>{/if}
