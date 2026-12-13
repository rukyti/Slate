<script lang="ts">
  import type { Settings } from "../../types";
  import type { Saver } from "./saver.svelte";
  import SettingRow from "./SettingRow.svelte";
  import ToggleRow from "./ToggleRow.svelte";

  let { s, saver }: { s: Settings; saver: Saver } = $props();
  const n = $derived(s.notifications);
  const off = $derived(!n.enabled);
</script>

<ToggleRow label="Enable notifications" help="Off by default. Slate never repeats a notification for the same task." checked={n.enabled} error={saver.errors.enabled}
  onchange={(v) => saver.save("enabled", (x) => { x.notifications.enabled = v; })} />
<div class="set-subgroup" class:disabled={off} aria-disabled={off}>
  <ToggleRow label="Task reminders" help="At a task’s reminder time, if it has one." checked={n.taskReminders} disabled={off} error={saver.errors.taskReminders}
    onchange={(v) => saver.save("taskReminders", (x) => { x.notifications.taskReminders = v; })} />
  <ToggleRow label="Deadline reminders" checked={n.deadlineReminders} disabled={off} error={saver.errors.deadlineReminders}
    onchange={(v) => saver.save("deadlineReminders", (x) => { x.notifications.deadlineReminders = v; })} />
  <SettingRow label="Remind before deadline" forId="set-lead" help="Minutes before a deadline." error={saver.errors.deadlineLeadMinutes}>
    <input id="set-lead" type="number" min="1" max="1440" step="5" class="num-input" value={n.deadlineLeadMinutes} disabled={off || !n.deadlineReminders}
      onchange={(e) => { const v = Math.round(Number(e.currentTarget.value)); void saver.save("deadlineLeadMinutes", (x) => { x.notifications.deadlineLeadMinutes = v; }); }} />
  </SettingRow>
  <ToggleRow label="Overdue reminders" help="Once, when a task becomes overdue." checked={n.overdueReminders} disabled={off} error={saver.errors.overdueReminders}
    onchange={(v) => saver.save("overdueReminders", (x) => { x.notifications.overdueReminders = v; })} />
  <ToggleRow label="Daily summary" checked={n.dailySummary} disabled={off} error={saver.errors.dailySummary}
    onchange={(v) => saver.save("dailySummary", (x) => { x.notifications.dailySummary = v; })} />
  <SettingRow label="Summary time" forId="set-sumtime" error={saver.errors.dailySummaryTime}>
    <input id="set-sumtime" type="time" value={n.dailySummaryTime} disabled={off || !n.dailySummary}
      onchange={(e) => { const v = e.currentTarget.value; if (v) void saver.save("dailySummaryTime", (x) => { x.notifications.dailySummaryTime = v; }); }} />
  </SettingRow>
  <ToggleRow label="Quiet hours" help="No notifications are shown during these hours." checked={n.quietHours} disabled={off} error={saver.errors.quietHours}
    onchange={(v) => saver.save("quietHours", (x) => { x.notifications.quietHours = v; })} />
  <SettingRow label="Quiet from" forId="set-qstart" error={saver.errors.quietStart ?? saver.errors.quietEnd}>
    <span class="time-range">
      <input id="set-qstart" type="time" value={n.quietStart} disabled={off || !n.quietHours}
        onchange={(e) => { const v = e.currentTarget.value; if (v) void saver.save("quietStart", (x) => { x.notifications.quietStart = v; }); }} />
      <span>to</span>
      <input type="time" aria-label="Quiet until" value={n.quietEnd} disabled={off || !n.quietHours}
        onchange={(e) => { const v = e.currentTarget.value; if (v) void saver.save("quietEnd", (x) => { x.notifications.quietEnd = v; }); }} />
    </span>
  </SettingRow>
</div>
