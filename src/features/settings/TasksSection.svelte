<script lang="ts">
  import type { CompletedOrdering, MissedBehavior, Priority, Section, Settings } from "../../types";
  import type { Saver } from "./saver.svelte";
  import SettingRow from "./SettingRow.svelte";
  import ToggleRow from "./ToggleRow.svelte";
  import { PRIORITY_LABEL, PRIORITY_ORDER, SECTION_LABEL } from "../history/labels";

  let { s, saver }: { s: Settings; saver: Saver } = $props();
  const t = $derived(s.tasks);

  const MISSED: { v: MissedBehavior; l: string; d: string }[] = [
    { v: "mark_missed", l: "Mark missed and continue", d: "At the end of its period an unfinished task is recorded as missed, and the next occurrence starts fresh. Recommended." },
    { v: "carry_forward", l: "Carry forward", d: "Unfinished tasks move into the next period and stay on the widget until done or skipped. History still records the original period." },
    { v: "keep_overdue", l: "Keep overdue visible", d: "Unfinished tasks stay visible as overdue until you resolve them. Older ones are grouped in a collapsible overdue section." },
  ];
</script>

<SettingRow label="Default section" forId="set-dsec" help="Used for new tasks; also sets how often they repeat." error={saver.errors.defaultSection}>
  <select id="set-dsec" value={t.defaultSection} onchange={(e) => { const v = e.currentTarget.value as Section; void saver.save("defaultSection", (x) => { x.tasks.defaultSection = v; }); }}>
    {#each Object.entries(SECTION_LABEL) as [v, l] (v)}<option value={v}>{l}</option>{/each}
  </select>
</SettingRow>
<SettingRow label="Default priority" forId="set-dprio" error={saver.errors.defaultPriority}>
  <select id="set-dprio" value={t.defaultPriority} onchange={(e) => { const v = e.currentTarget.value as Priority; void saver.save("defaultPriority", (x) => { x.tasks.defaultPriority = v; }); }}>
    {#each PRIORITY_ORDER as p (p)}<option value={p}>{PRIORITY_LABEL[p]}</option>{/each}
  </select>
</SettingRow>
<ToggleRow label="Recurring by default" help="New daily, weekly and monthly tasks repeat every period." checked={t.defaultRecurring} error={saver.errors.defaultRecurring}
  onchange={(v) => saver.save("defaultRecurring", (x) => { x.tasks.defaultRecurring = v; })} />

<SettingRow label="Missed-task behaviour" error={saver.errors.missedBehavior} stack>
  <div class="radio-list" role="radiogroup" aria-label="Missed-task behaviour">
    {#each MISSED as m (m.v)}
      <label class="radio-opt">
        <input type="radio" name="missed-behavior" value={m.v} checked={t.missedBehavior === m.v}
          onchange={() => saver.save("missedBehavior", (x) => { x.tasks.missedBehavior = m.v; })} />
        <span><span class="radio-title">{m.l}</span><span class="set-help">{m.d}</span></span>
      </label>
    {/each}
  </div>
</SettingRow>

<SettingRow label="Completed task ordering" forId="set-corder" error={saver.errors.completedOrdering}>
  <select id="set-corder" value={t.completedOrdering} onchange={(e) => { const v = e.currentTarget.value as CompletedOrdering; void saver.save("completedOrdering", (x) => { x.tasks.completedOrdering = v; }); }}>
    <option value="in_place">Keep in place</option>
    <option value="bottom">Move to bottom of section</option>
  </select>
</SettingRow>
