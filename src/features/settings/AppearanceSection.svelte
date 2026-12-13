<!--
  Settings > Appearance: theme (light / dark / system), screen tint swatches, text size, zoom, animations.
  Zoom here is the dashboard's own; every window has the same keyboard zoom and remembers its own factor.
-->
<script lang="ts">
  import type { FontSize, LcdTint, Settings, ThemeMode } from "../../types";
  import type { Saver } from "./saver.svelte";
  import SettingRow from "./SettingRow.svelte";
  import ToggleRow from "./ToggleRow.svelte";
  import KeySeg from "./KeySeg.svelte";
  import { zoom, formatZoom, stepZoom, ZOOM_MIN, ZOOM_MAX } from "../../utils/zoom";

  let { s, saver }: { s: Settings; saver: Saver } = $props();
  const a = $derived(s.appearance);

  const THEMES: { value: ThemeMode; label: string }[] = [
    { value: "light", label: "Light" }, { value: "dark", label: "Dark" }, { value: "system", label: "System" },
  ];
  const TINTS: { value: LcdTint; label: string; swatch: string; title: string }[] = [
    { value: "sage", label: "Sage", swatch: "sage", title: "Sage" },
    { value: "grey", label: "Grey", swatch: "grey", title: "Grey" },
    { value: "amber", label: "Amber", swatch: "amber", title: "Amber" },
  ];
  const SIZES: { value: FontSize; label: string; aria: string; cls: string }[] = [
    { value: "small", label: "A", aria: "Small", cls: "fs-small" },
    { value: "medium", label: "A", aria: "Medium", cls: "fs-medium" },
    { value: "large", label: "A", aria: "Large", cls: "fs-large" },
  ];

  let factor = $state(zoom.factor);
  $effect(() => zoom.subscribe((f) => (factor = f)));
  const setZoom = (f: number) => void zoom.set(f, { quiet: true });
</script>

<SettingRow label="Theme" error={saver.errors.theme}>
  <KeySeg label="Theme" options={THEMES} value={a.theme} onchange={(v) => saver.save("theme", (x) => { x.appearance.theme = v; })} />
</SettingRow>
<SettingRow label="Screen tint" error={saver.errors.lcdTint}>
  <KeySeg label="Screen tint" options={TINTS} value={a.lcdTint} swatches onchange={(v) => saver.save("lcdTint", (x) => { x.appearance.lcdTint = v; })} />
</SettingRow>
<SettingRow label="Text size" error={saver.errors.fontSize}>
  <KeySeg label="Text size" options={SIZES} value={a.fontSize} onchange={(v) => saver.save("fontSize", (x) => { x.appearance.fontSize = v; })} />
</SettingRow>
<SettingRow label="Zoom" help="Ctrl + and Ctrl − (or Ctrl + mouse wheel) zoom any window; Ctrl 0 resets. Each window remembers its own zoom.">
  <span class="zoom-ctl" role="group" aria-label="Dashboard zoom">
    <button type="button" class="btn btn-sm zoom-step" aria-label="Zoom out" disabled={factor <= ZOOM_MIN} onclick={() => setZoom(stepZoom(zoom.factor, -1))}>−</button>
    <output class="zoom-val lcd-dot" aria-label="Dashboard zoom">{formatZoom(factor)}</output>
    <button type="button" class="btn btn-sm zoom-step" aria-label="Zoom in" disabled={factor >= ZOOM_MAX} onclick={() => setZoom(stepZoom(zoom.factor, 1))}>+</button>
    <button type="button" class="btn btn-sm btn-ghost" disabled={factor === 1} onclick={() => setZoom(1)}>Reset</button>
  </span>
</SettingRow>
<ToggleRow label="Animations" checked={a.animations} error={saver.errors.animations}
  onchange={(v) => saver.save("animations", (x) => { x.appearance.animations = v; })} />

<style>
  .zoom-ctl { display: inline-flex; align-items: center; gap: 4px; }
  .zoom-step { width: 28px; padding: 0; font-weight: 700; }
  .zoom-val { min-width: 44px; text-align: center; }
</style>
