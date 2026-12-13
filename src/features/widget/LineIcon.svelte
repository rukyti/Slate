<!--
  Thin line glyphs for the sticky widget (Windows Sticky Notes style): drawn on a 12x12 grid
  with a 1px stroke in currentColor, so they stay crisp at 10-12px. Decorative: aria-hidden.
  `fill` parts (the dots of "more" and "grip") are drawn as tiny filled squares.
  Usage: <LineIcon name="plus" />  <LineIcon name="close" size={10} />
  The "sticky" glyph (a note with a folded corner) is also the dashboard's "Switch to sticky
  view" key, so both mode-switch keys look alike.
-->
<script lang="ts" module>
  export const LINE_ICONS = {
    plus: { d: "M6 1.5v9M1.5 6h9" },
    close: { d: "M2.5 2.5l7 7M9.5 2.5l-7 7" },
    minimize: { d: "M2 6.5h8" },
    more: { fill: "M1.5 5.5h1.2v1.2H1.5zM5.4 5.5h1.2v1.2H5.4zM9.3 5.5h1.2v1.2H9.3z" },
    sticky: { d: "M2 2h8v5L7 10H2zM10 7H7v3" },
    lock: { d: "M3 5.5h6v5H3zM4.5 5.5V4a1.5 1.5 0 0 1 3 0v1.5" },
    check: { d: "M2.5 6.2l2.3 2.3 4.7-5" },
    clock: { d: "M6 3.5V6l1.7 1.2M10.5 6a4.5 4.5 0 1 1-9 0 4.5 4.5 0 0 1 9 0z" },
    hourglass: { d: "M3 1.5h6M3 10.5h6M3.5 1.5c0 3 5 3 5 4.5s-5 1.5-5 4.5M8.5 1.5c0 3-5 3-5 4.5s5 1.5 5 4.5" },
    alert: { d: "M6 4.5v2.5M6 8.5v.5M6 1.5l4.8 8.5H1.2z" },
    grip: { fill: "M4 2h1.2v1.2H4zM6.8 2H8v1.2H6.8zM4 5.4h1.2v1.2H4zM6.8 5.4H8v1.2H6.8zM4 8.8h1.2V10H4zM6.8 8.8H8V10H6.8z" },
    chevronDown: { d: "M3 4.5l3 3 3-3" },
    chevronUp: { d: "M3 7.5l3-3 3 3" },
    resize: { d: "M10.5 5l-5.5 5.5M10.5 8.5l-2 2" },
    enter: { d: "M9.5 2.5v4h-7M4.5 4.5l-2 2 2 2" },
  } satisfies Record<string, { d?: string; fill?: string }>;
  export type LineIconName = keyof typeof LINE_ICONS;
</script>

<script lang="ts">
  let { name, size = 12 }: { name: LineIconName; size?: number } = $props();
  const icon = $derived(LINE_ICONS[name] as { d?: string; fill?: string });
</script>

<svg class="ln-icon" width={size} height={size} viewBox="0 0 12 12" aria-hidden="true" focusable="false">
  {#if icon.d}<path d={icon.d} fill="none" stroke="currentColor" stroke-width="1" stroke-linecap="square" stroke-linejoin="miter" />{/if}
  {#if icon.fill}<path d={icon.fill} fill="currentColor" />{/if}
</svg>
