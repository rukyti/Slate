<!-- Multi-select weekday chips (bitmask, bit0 = Monday), ordered from the configured week start. -->
<script lang="ts">
  import { hasWeekday, orderedWeekdays, toggleWeekday } from "./editorModel";

  let { value, onchange, weekStart = 0, label, disabled = false }: {
    value: number;
    onchange: (mask: number) => void;
    weekStart?: number;
    label: string;
    disabled?: boolean;
  } = $props();

  const days = $derived(orderedWeekdays(weekStart));
</script>

<div class="wd" role="group" aria-label={label}>
  {#each days as d (d.bit)}
    <button
      type="button"
      class="wd-chip"
      aria-pressed={hasWeekday(value, d.bit)}
      aria-label={d.long}
      title={d.long}
      {disabled}
      onclick={() => onchange(toggleWeekday(value, d.bit))}
    >{d.short}</button>
  {/each}
</div>

<style>
  .wd { display: flex; gap: 3px; flex-wrap: wrap; }
  .wd-chip {
    min-width: 2.15em;
    padding: 2px 0;
    border-radius: 5px;
    border: 1px solid var(--border, rgba(0, 0, 0, 0.14));
    background: transparent;
    color: var(--fg-muted, #555);
    font-size: 0.84em;
    transition: background-color var(--dur, 120ms) var(--ease, ease), color var(--dur, 120ms) var(--ease, ease);
  }
  .wd-chip:hover:not(:disabled) { color: var(--fg, #222); }
  .wd-chip[aria-pressed="true"] {
    background: var(--accent, #2f6fd6);
    border-color: var(--accent, #2f6fd6);
    color: var(--accent-fg, #fff);
  }
  .wd-chip:disabled { opacity: 0.55; }
</style>
