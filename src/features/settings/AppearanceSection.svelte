<!-- Settings > Appearance: theme (light / dark / system), screen tint swatches, text size, animations. -->
<script lang="ts">
  import type { FontSize, LcdTint, Settings, ThemeMode } from "../../types";
  import type { Saver } from "./saver.svelte";
  import SettingRow from "./SettingRow.svelte";
  import ToggleRow from "./ToggleRow.svelte";
  import KeySeg from "./KeySeg.svelte";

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
<ToggleRow label="Animations" checked={a.animations} error={saver.errors.animations}
  onchange={(v) => saver.save("animations", (x) => { x.appearance.animations = v; })} />
