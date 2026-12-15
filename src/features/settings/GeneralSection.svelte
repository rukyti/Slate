<!--
  Settings, main groups in two columns. Top: Startup, System tray, Keyboard shortcuts |
  Appearance, Sticky notes, Widget. Below: Tasks, Notifications | Widget details,
  Date & time.
-->
<script lang="ts">
  import type { CloseAction, DateFormat, Settings, TimeFormat, TrayClick } from "../../types";
  import type { Saver } from "./saver.svelte";
  import SettingRow from "./SettingRow.svelte";
  import ToggleRow from "./ToggleRow.svelte";
  import SettingGroup from "./SettingGroup.svelte";
  import KeySeg from "./KeySeg.svelte";
  import ShortcutsSection from "./ShortcutsSection.svelte";
  import TasksSection from "./TasksSection.svelte";
  import AppearanceSection from "./AppearanceSection.svelte";
  import StickyNotesSection from "./StickyNotesSection.svelte";
  import WidgetSection from "./WidgetSection.svelte";
  import WidgetMoreSection from "./WidgetMoreSection.svelte";
  import NotificationsSection from "./NotificationsSection.svelte";
  import { WEEKDAY_LONG } from "../history/labels";

  let { s, saver }: { s: Settings; saver: Saver } = $props();
  const g = $derived(s.general);
  const ex = new Date(2026, 11, 24, 15, 30);
  const TIME: { v: TimeFormat; l: string }[] = [
    { v: "system", l: "System default" },
    { v: "h24", l: "24-hour (15:30)" },
    { v: "h12", l: "12-hour (3:30 PM)" },
  ];
  const DATE: { v: DateFormat; l: string }[] = [
    { v: "system", l: `System default (${ex.toLocaleDateString(undefined, { day: "numeric", month: "short" })})` },
    { v: "dmy", l: "24 Dec" },
    { v: "mdy", l: "Dec 24" },
    { v: "ymd", l: "2026-12-24" },
  ];
  const CLOSE: { value: CloseAction; label: string }[] = [{ value: "quit", label: "Quits" }, { value: "hide_to_tray", label: "Hides to tray" }];
  const TRAY: { value: TrayClick; label: string }[] = [{ value: "dashboard", label: "Dashboard" }, { value: "widget", label: "Widget" }, { value: "quick_add", label: "Quick add" }];
</script>

<div class="settings-cols">
  <div class="settings-col">
    <SettingGroup legend="Startup" id="set-general">
      <ToggleRow label="Launch Slate when I sign in" checked={g.launchOnStartup}
        error={saver.errors.launchOnStartup} onchange={(v) => saver.save("launchOnStartup", (x) => { x.general.launchOnStartup = v; })} />
      <ToggleRow label="Show the widget on start" checked={g.startWithWidgetVisible} error={saver.errors.startWithWidgetVisible}
        onchange={(v) => saver.save("startWithWidgetVisible", (x) => { x.general.startWithWidgetVisible = v; })} />
      <SettingRow label="New day starts at" forId="set-reset" error={saver.errors.dailyResetTime}>
        <input id="set-reset" class="time-input" type="time" value={g.dailyResetTime}
          title="Work done before this time counts for the day before. Weekly and monthly periods use the same boundary."
          onchange={(e) => { const v = e.currentTarget.value; if (v) void saver.save("dailyResetTime", (x) => { x.general.dailyResetTime = v; }); }} />
      </SettingRow>
    </SettingGroup>

    <SettingGroup legend="System tray">
      <SettingRow label="Closing the window" error={saver.errors.closeAction}>
        <KeySeg label="Closing the window" options={CLOSE} value={g.closeAction}
          onchange={(v) => saver.save("closeAction", (x) => { x.general.closeAction = v; })} />
      </SettingRow>
      <SettingRow label="Tray icon opens" error={saver.errors.trayClick}>
        <KeySeg label="Tray icon opens" options={TRAY} value={g.trayClick}
          onchange={(v) => saver.save("trayClick", (x) => { x.general.trayClick = v; })} />
      </SettingRow>
      <ToggleRow label="Minimise to tray" checked={g.minimiseToTray}
        error={saver.errors.minimiseToTray} onchange={(v) => saver.save("minimiseToTray", (x) => { x.general.minimiseToTray = v; })} />
    </SettingGroup>

    <SettingGroup legend="Keyboard shortcuts">
      <ShortcutsSection {s} {saver} />
    </SettingGroup>
  </div>

  <div class="settings-col">
    <SettingGroup legend="Appearance">
      <AppearanceSection {s} {saver} />
    </SettingGroup>
    <SettingGroup legend="Sticky notes" id="set-sticky">
      <StickyNotesSection {s} {saver} />
    </SettingGroup>
    <SettingGroup legend="Widget">
      <WidgetSection {s} {saver} />
    </SettingGroup>
  </div>
</div>

<div class="settings-cols">
  <div class="settings-col">
    <SettingGroup legend="Tasks">
      <TasksSection {s} {saver} />
    </SettingGroup>
    <SettingGroup legend="Notifications" id="set-notifications">
      <NotificationsSection {s} {saver} />
    </SettingGroup>
  </div>

  <div class="settings-col">
    <SettingGroup legend="Widget details">
      <WidgetMoreSection {s} {saver} />
    </SettingGroup>
    <SettingGroup legend="Date & time">
      <SettingRow label="Week starts on" forId="set-weekstart" error={saver.errors.weekStart}>
        <select id="set-weekstart" value={g.weekStart} onchange={(e) => { const v = Number(e.currentTarget.value); void saver.save("weekStart", (x) => { x.general.weekStart = v; }); }}>
          {#each WEEKDAY_LONG as d, i (d)}<option value={i}>{d}</option>{/each}
        </select>
      </SettingRow>
      <SettingRow label="Time format" forId="set-time" error={saver.errors.timeFormat}>
        <select id="set-time" value={g.timeFormat} onchange={(e) => { const v = e.currentTarget.value as TimeFormat; void saver.save("timeFormat", (x) => { x.general.timeFormat = v; }); }}>
          {#each TIME as o (o.v)}<option value={o.v}>{o.l}</option>{/each}
        </select>
      </SettingRow>
      <SettingRow label="Date format" forId="set-date" error={saver.errors.dateFormat}>
        <select id="set-date" value={g.dateFormat} onchange={(e) => { const v = e.currentTarget.value as DateFormat; void saver.save("dateFormat", (x) => { x.general.dateFormat = v; }); }}>
          {#each DATE as o (o.v)}<option value={o.v}>{o.l}</option>{/each}
        </select>
      </SettingRow>
    </SettingGroup>
  </div>
</div>
