<!--
  Editable list of weekly commitment blocks (weekday, start, end, label) plus an "Add shift"
  helper that adds one block per selected weekday. Validation is done by the parent
  (validateBlocks) and passed back in as `errors` keyed by row index.
-->
<script lang="ts">
  import type { BlockInput } from "../../types";
  import Icon from "../../components/Icon.svelte";
  import { isOvernight, LABEL_MAX, shiftBlocks, WEEKDAY_LONG, WEEKDAY_SHORT, type BlockErrors } from "./scheduleModel";

  let { rows = $bindable(), errors = {} }: { rows: BlockInput[]; errors?: BlockErrors } = $props();

  let shiftMask = $state(0);
  let shiftStart = $state("09:00");
  let shiftEnd = $state("17:00");
  let shiftLabel = $state("Work");
  let shiftError = $state<string | null>(null);

  function update(i: number, patch: Partial<BlockInput>) {
    rows = rows.map((r, j) => (j === i ? { ...r, ...patch } : r));
  }
  function remove(i: number) { rows = rows.filter((_, j) => j !== i); }
  function addRow() {
    const last = rows[rows.length - 1];
    rows = [...rows, { weekday: last ? Math.min(6, last.weekday + 1) : 0, start: last?.start ?? "09:00", end: last?.end ?? "17:00", label: last?.label ?? "" }];
  }
  function addShift() {
    if (!shiftMask) { shiftError = "Pick at least one day."; return; }
    if (!shiftLabel.trim()) { shiftError = "Enter a label."; return; }
    if (shiftStart === shiftEnd) { shiftError = "End time must differ from the start time."; return; }
    shiftError = null;
    rows = [...rows, ...shiftBlocks(shiftMask, shiftStart, shiftEnd, shiftLabel)];
    shiftMask = 0;
  }
</script>

<div class="blk-editor">
  {#if rows.length === 0}
    <p class="muted small">No blocks yet. Add a shift below or add rows one at a time.</p>
  {:else}
    <ul class="blk-rows" aria-label="Blocks">
      {#each rows as r, i (i)}
        <li class="blk-row" class:invalid={errors[i]}>
          <select aria-label="Day" value={String(r.weekday)} onchange={(e) => update(i, { weekday: Number(e.currentTarget.value) })}>
            {#each WEEKDAY_LONG as d, wd (wd)}<option value={String(wd)}>{d}</option>{/each}
          </select>
          <input type="time" aria-label="Start" value={r.start} oninput={(e) => update(i, { start: e.currentTarget.value })} />
          <span class="muted">–</span>
          <input type="time" aria-label="End" value={r.end} oninput={(e) => update(i, { end: e.currentTarget.value })} />
          <input type="text" aria-label="Label" placeholder="Label" maxlength={LABEL_MAX} value={r.label} oninput={(e) => update(i, { label: e.currentTarget.value })} />
          <button type="button" class="icon-btn" aria-label="Remove block" title="Remove" onclick={() => remove(i)}><Icon name="trash" size={14} /></button>
          {#if errors[i]}<p class="field-error blk-msg" role="alert">{errors[i]}</p>
          {:else if isOvernight(r.start, r.end)}<p class="muted small blk-msg">Ends the next day (overnight).</p>{/if}
        </li>
      {/each}
    </ul>
  {/if}
  <button type="button" class="btn btn-sm" onclick={addRow}><Icon name="plus" size={14} /> Add row</button>

  <fieldset class="blk-shift">
    <legend>Add shift</legend>
    <div class="blk-days" role="group" aria-label="Shift days">
      {#each WEEKDAY_SHORT as d, wd (wd)}
        <label class="blk-day"><input type="checkbox" checked={(shiftMask & (1 << wd)) !== 0} onchange={() => (shiftMask ^= 1 << wd)} aria-label={WEEKDAY_LONG[wd]} />{d}</label>
      {/each}
    </div>
    <div class="blk-shift-row">
      <input type="time" aria-label="Shift start" bind:value={shiftStart} />
      <span class="muted">–</span>
      <input type="time" aria-label="Shift end" bind:value={shiftEnd} />
      <input type="text" aria-label="Shift label" placeholder="e.g. Work" maxlength={LABEL_MAX} bind:value={shiftLabel} />
      <button type="button" class="btn btn-sm" onclick={addShift}>Add shift</button>
    </div>
    {#if shiftError}<p class="field-error" role="alert">{shiftError}</p>
    {:else if isOvernight(shiftStart, shiftEnd)}<p class="muted small">Ends the next day (overnight).</p>{/if}
  </fieldset>
</div>
