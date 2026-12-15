<!--
  Thin line glyphs (Windows Sticky Notes style), used by every window: drawn on a 12x12 grid
  with a 1px stroke in currentColor, so they stay crisp at 10-16px. Decorative: aria-hidden.
  `fill` parts (the dots of "more" and "grip") are drawn as tiny filled squares.
  Usage: <LineIcon name="plus" />  <LineIcon name="close" size={10} />
  "dashboard" (a panel with a sidebar, like the dashboard's layout) is only used to go to the
  dashboard; "sticky" (a note with a folded corner) only to come back to the sticky.
-->
<script lang="ts" module>
  export const LINE_ICONS = {
    plus: { d: "M6 1.5v9M1.5 6h9" },
    close: { d: "M2.5 2.5l7 7M9.5 2.5l-7 7" },
    minimize: { d: "M2 6.5h8" },
    more: { fill: "M1.5 5.5h1.2v1.2H1.5zM5.4 5.5h1.2v1.2H5.4zM9.3 5.5h1.2v1.2H9.3z" },
    sticky: { d: "M2 2h8v5L7 10H2zM10 7H7v3" },
    dashboard: { d: "M1.5 1.5h9v9h-9zM5 1.5v9M5 6h5.5" },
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
    chevronLeft: { d: "M7.5 3l-3 3 3 3" },
    chevronRight: { d: "M4.5 3l3 3-3 3" },
    search: { d: "M5 8.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM7.5 7.5l3 3" },
    info: { d: "M6 5.5v3M6 3.5v.5M10.5 6a4.5 4.5 0 1 1-9 0 4.5 4.5 0 0 1 9 0z" },
    calendar: { d: "M1.5 2.5h9v8h-9zM1.5 5h9M4 1.5v2M8 1.5v2" },
    folder: { d: "M1.5 2.5H5l1 1.5h4.5v6h-9z" },
    edit: { d: "M1.5 10.5H4l6-6L7.5 2l-6 6zM6.5 3l2.5 2.5" },
    copy: { d: "M4.5 4.5h6v6h-6zM1.5 7.5v-6h6" },
    trash: { d: "M1.5 3h9M4.5 3V1.5h3V3M2.5 3L3 10.5h6L9.5 3M5 5v3.5M7 5v3.5" },
    archive: { d: "M1.5 2h9v2.5h-9zM2.5 4.5v6h7v-6M5 6.5h2" },
    undo: { d: "M4 2.5L1.5 5 4 7.5M1.5 5H7a2.5 2.5 0 0 1 0 5H5" },
    skip: { d: "M2.5 2.5l5 3.5-5 3.5zM9.5 2.5v7" },
    play: { d: "M3.5 2.5l6 3.5-6 3.5z" },
    pause: { d: "M4 2.5v7M8 2.5v7" },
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
