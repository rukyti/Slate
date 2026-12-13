<!--
  Retro pixel icon (bitmaps in pixelIcons.ts), drawn at 2x by default with crisp edges in
  currentColor. Decorative unless `label` is given.
  Usage: <PixelIcon name="check" />  <PixelIcon name="alert" label="Conflict" scale={3} />
-->
<script lang="ts">
  import { PIXEL_ICONS, type PixelIconName } from "./pixelIcons";

  let { name, scale = 2, label = undefined }: { name: PixelIconName; scale?: number; label?: string } = $props();

  const icon = $derived(PIXEL_ICONS[name]);
</script>

<svg
  class="px-icon"
  width={icon.w * scale}
  height={icon.h * scale}
  viewBox="0 0 {icon.w} {icon.h}"
  shape-rendering="crispEdges"
  fill="currentColor"
  role={label ? "img" : undefined}
  aria-label={label}
  aria-hidden={label ? undefined : "true"}
  focusable="false"
><path d={icon.d} /></svg>

<style>
  .px-icon { display: block; flex: none; }
</style>
