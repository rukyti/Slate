<!--
  Settings > Widget details: placement (desktop integration), opening tab, what the widget
  shows, note colour and position reset.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../../services/api";
  import type { DesktopMode, PlatformInfo, Section, Settings, WidgetColor } from "../../types";
  import type { Saver } from "./saver.svelte";
  import SettingRow from "./SettingRow.svelte";
  import ToggleRow from "./ToggleRow.svelte";
  import KeySeg from "./KeySeg.svelte";

  let { s, saver }: { s: Settings; saver: Saver } = $props();
  const w = $derived(s.widget);
  const a = $derived(s.appearance);
  let platform = $state<PlatformInfo | null>(null);
  let resetMsg = $state<string | null>(null);
  let resetErr = $state<string | null>(null);

  async function loadPlatform() { try { platform = await api.platformInfo(); } catch { platform = null; } }
  onMount(() => { void loadPlatform(); });

  const OPENS: { value: Section; label: string }[] = [{ value: "daily", label: "Today" }, { value: "weekly", label: "Week" }, { value: "monthly", label: "Month" }];
  const MODES: { v: DesktopMode; l: string; d: string }[] = [
    { v: "desktop", l: "Desktop layer", d: "Kept behind your windows; falls back automatically." },
    { v: "bottom", l: "Keep below", d: "Asks the window manager to keep the widget below other windows." },
    { v: "normal", l: "Normal window", d: "An ordinary window that is never on top." },
  ];
  const COLORS: { v: WidgetColor; l: string }[] = [
    { v: "classic_yellow", l: "Classic yellow" }, { v: "soft_sage", l: "Soft sage" }, { v: "dusty_blue", l: "Dusty blue" },
    { v: "soft_pink", l: "Soft pink" }, { v: "warm_white", l: "Warm white" }, { v: "graphite", l: "Graphite" },
  ];

  const LAYER: Record<string, string> = {
    "desktop-layer": "Pinned to the desktop layer",
    "keep-below": "Kept below other windows",
    "normal-window": "Ordinary window (not on top)",
  };

  let mode = $derived(MODES.find((m) => m.v === w.desktopMode) ?? MODES[0]);

  async function setMode(v: DesktopMode) {
    await saver.save("desktopMode", (x) => { x.widget.desktopMode = v; });
    await loadPlatform();
  }

  async function resetPosition() {
    resetMsg = resetErr = null;
    try { await api.resetWidgetPosition(); resetMsg = "Widget moved back to its default position."; }
    catch (e) { resetErr = e instanceof Error ? e.message : String(e); }
  }
</script>

<SettingRow label="Placement" forId="set-placement" help={mode.d} error={saver.errors.desktopMode}>
  <label class="select-key">
    <select id="set-placement" value={w.desktopMode} onchange={(e) => void setMode(e.currentTarget.value as DesktopMode)}>
      {#each MODES as m (m.v)}<option value={m.v}>{m.l}</option>{/each}
    </select>
  </label>
  {#snippet extra()}
    {#if platform}
      <div class="platform-note" role="status">
        <p><strong>On this system:</strong> {LAYER[platform.widgetLayerEffective] ?? platform.widgetLayerEffective}
          <span class="muted">({platform.os}{platform.sessionType !== "unknown" ? `, ${platform.sessionType}` : ""}{platform.desktopEnvironment ? `, ${platform.desktopEnvironment}` : ""})</span></p>
        {#if platform.notes.length}
          <ul>{#each platform.notes as n, i (i)}<li>{n}</li>{/each}</ul>
        {/if}
      </div>
    {/if}
  {/snippet}
</SettingRow>
<SettingRow label="Opens on" error={saver.errors.opensOn}>
  <KeySeg label="Opens on" options={OPENS} value={w.opensOn} onchange={(v) => saver.save("opensOn", (x) => { x.widget.opensOn = v; })} />
</SettingRow>
<ToggleRow label="Show progress indicators" checked={a.showProgress} error={saver.errors.showProgress}
  onchange={(v) => saver.save("showProgress", (x) => { x.appearance.showProgress = v; })} />
<ToggleRow label="Compact mode" help="Tighter spacing in the widget." checked={a.compact} error={saver.errors.compact}
  onchange={(v) => saver.save("compact", (x) => { x.appearance.compact = v; })} />
<ToggleRow label="Show section headings" checked={w.showSectionHeadings} error={saver.errors.showSectionHeadings}
  onchange={(v) => saver.save("showSectionHeadings", (x) => { x.widget.showSectionHeadings = v; })} />
<ToggleRow label="Collapse empty sections" checked={w.collapseEmptySections} error={saver.errors.collapseEmptySections}
  onchange={(v) => saver.save("collapseEmptySections", (x) => { x.widget.collapseEmptySections = v; })} />
<ToggleRow label="Remember dimensions" checked={w.rememberDimensions} error={saver.errors.rememberDimensions}
  onchange={(v) => saver.save("rememberDimensions", (x) => { x.widget.rememberDimensions = v; })} />
<SettingRow label="Note colour" forId="set-color" help="Colour of the classic sticky-note style." error={saver.errors.widgetColor}>
  <label class="select-key">
    <select id="set-color" value={a.widgetColor} onchange={(e) => { const v = e.currentTarget.value as WidgetColor; void saver.save("widgetColor", (x) => { x.appearance.widgetColor = v; }); }}>
      {#each COLORS as c (c.v)}<option value={c.v}>{c.l}</option>{/each}
    </select>
  </label>
</SettingRow>
<SettingRow label="Reset position" help="Moves the widget to the default corner of the primary display." error={resetErr ?? undefined}>
  <button type="button" class="btn btn-sm" onclick={resetPosition}>Reset position</button>
  {#snippet extra()}{#if resetMsg}<p class="set-ok" role="status">{resetMsg}</p>{/if}{/snippet}
</SettingRow>
