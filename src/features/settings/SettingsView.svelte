<!--
  Settings (Slate Retro, simpler pass): one scrolling page, auto-saved on change through the
  shared settings store (no Save button). Groups have a bold heading over a hairline, in two
  columns: the essentials first (as in the design), then Tasks, Notifications, Widget
  details, Date & time, Data & backup and About. The old section names (notifications,
  data, backup, about) scroll to their group.
-->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import { settings } from "../../stores/settings.svelte";
  import { formatTime } from "../../utils/format";
  import { createSaver } from "./saver.svelte";
  import { nav } from "../dashboard/nav.svelte";
  import PixelIcon from "../dashboard/PixelIcon.svelte";
  import SettingGroup from "./SettingGroup.svelte";
  import GeneralSection from "./GeneralSection.svelte";
  import DataSection from "./DataSection.svelte";
  import AboutSection from "./AboutSection.svelte";

  let loadError = $state<string | null>(null);
  const saver = createSaver();

  onMount(() => {
    if (!settings.value) settings.start().catch((e) => (loadError = e instanceof Error ? e.message : String(e)));
  });

  // Scroll to the group named by an alias route (e.g. "backup"), then forget it.
  $effect(() => {
    const target = nav.settingsTab;
    if (target === "general" || !settings.value) return;
    void tick().then(() => {
      document.getElementById(`set-${target}`)?.scrollIntoView?.({ block: "start" });
      nav.settingsTab = "general";
    });
  });
</script>

<section class="view view-settings" aria-labelledby="set-title">
  <header class="view-head">
    <div class="view-titles">
      <h1 id="set-title">Settings</h1>
      <p class="view-sub">Changes save automatically.</p>
    </div>
    <p class="saved-at" role="status">
      {#if saver.savedAt}<PixelIcon name="completed" />Saved {formatTime(saver.savedAt)}{/if}
    </p>
  </header>

  {#if loadError}
    <p class="banner banner-error" role="alert">Couldn’t load settings: {loadError}</p>
  {:else if !settings.value}
    <p class="muted">Loading…</p>
  {:else}
    {@const s = settings.value}
    <GeneralSection {s} {saver} />
    <DataSection {s} {saver} />
  {/if}
  <div class="settings-cols">
    <div class="settings-col">
      <SettingGroup legend="About" id="set-about"><AboutSection /></SettingGroup>
    </div>
  </div>
</section>
