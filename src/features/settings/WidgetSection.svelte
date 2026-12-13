<!-- Settings > Widget: size, background opacity, lock position, show completed tasks. -->
<script lang="ts">
  import type { Settings, WidgetSize } from "../../types";
  import type { Saver } from "./saver.svelte";
  import SettingRow from "./SettingRow.svelte";
  import ToggleRow from "./ToggleRow.svelte";
  import KeySeg from "./KeySeg.svelte";

  let { s, saver }: { s: Settings; saver: Saver } = $props();
  const w = $derived(s.widget);
  const a = $derived(s.appearance);

  const SIZES: { value: WidgetSize; label: string }[] = [
    { value: "small", label: "Small" }, { value: "medium", label: "Medium" }, { value: "large", label: "Large" },
  ];
  let opacityDraft = $state<number | null>(null);
  let opacity = $derived(opacityDraft ?? Math.round(a.widgetOpacity * 100));
</script>

<SettingRow label="Size" error={saver.errors.size}>
  <KeySeg label="Widget size" options={SIZES} value={w.size} onchange={(v) => saver.save("size", (x) => { x.widget.size = v; })} />
</SettingRow>
<SettingRow label="Background opacity" forId="set-opacity" error={saver.errors.widgetOpacity}>
  <span class="slider-wrap">
    <input id="set-opacity" class="lcd-range" type="range" min="35" max="100" step="5" value={opacity}
      style:--p={`${((opacity - 35) / 65) * 100}%`} title="Text stays fully opaque."
      oninput={(e) => (opacityDraft = Number(e.currentTarget.value))}
      onchange={async (e) => { const v = Number(e.currentTarget.value) / 100; await saver.save("widgetOpacity", (x) => { x.appearance.widgetOpacity = v; }); opacityDraft = null; }} />
    <output for="set-opacity" class="lcd-dot">{opacity}%</output>
  </span>
</SettingRow>
<ToggleRow label="Lock position" checked={w.locked} error={saver.errors.locked}
  onchange={(v) => saver.save("locked", (x) => { x.widget.locked = v; })} />
<ToggleRow label="Show completed tasks" checked={a.showCompleted} error={saver.errors.showCompleted}
  onchange={(v) => saver.save("showCompleted", (x) => { x.appearance.showCompleted = v; })} />
