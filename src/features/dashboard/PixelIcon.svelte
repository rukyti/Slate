<!-- Crisp 7x7 pixel icon (Slate Retro), drawn at 2x by default. Decorative: aria-hidden. -->
<script lang="ts">
  import { PIXEL_ICONS, type PixelIconName } from "./pixelIcons";
  let { name, size = 14 }: { name: PixelIconName; size?: number } = $props();
  let grid = $derived(name === "logo" ? 9 : name === "plusSmall" ? 3 : 7);
</script>

<svg class="px-icon" width={size} height={size} viewBox={`0 0 ${grid} ${grid}`} shape-rendering="crispEdges" fill="currentColor" aria-hidden="true" focusable="false"><path d={PIXEL_ICONS[name]} /></svg>
