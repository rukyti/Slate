<!--
  Editable list of weekly events (weekday, start, end, label, colour) plus an "Add event"
  helper that adds one block per selected weekday. When `dated` is bound (the week editor),
  the helper can also add a one-off event on a typed date ("16th", "16 Dec") instead.
  Validation is done by the parent (validateBlocks) and passed back in as `errors` keyed by
  row index.
-->
<script lang="ts">
  import type { BlockInput } from "../../types";
  import LineIcon from "../../components/LineIcon.svelte";
  import SegmentedControl from "../../components/form/SegmentedControl.svelte";
  import { formatHm } from "../../utils/format";
  import {
    EVENT_COLORS, eventColor, formatDayPreview, isOvernight, LABEL_MAX, parseDayInput, shiftBlocks, todayString,
    WEEKDAY_LONG, WEEKDAY_SHORT, type BlockErrors, type DatedEvent,
  } from "./scheduleModel";
  import type { EventColor } from "../../types";

  let { rows = $bindable(), dated = $bindable(), errors = {} }: { rows: BlockInput[]; dated?: DatedEvent[]; errors?: BlockErrors } = $props();

  let mode = $state<"weekly" | "date">("weekly");
  let shiftMask = $state(0);
  let dateText = $state("");
  let shiftStart = $state("09:00");
  let shiftEnd = $state("17:00");
  let shiftLabel = $state("Work");
  let shiftColor = $state<EventColor>("slate");
  let shiftError = $state<string | null>(null);
  let picker = $state<HTMLInputElement>();

  const pickedDate = $derived(dateText.trim() ? parseDayInput(dateText, todayString()) : null);

  function update(i: number, patch: Partial<BlockInput>) {
    rows = rows.map((r, j) => (j === i ? { ...r, ...patch } : r));
  }
  function remove(i: number) { rows = rows.filter((_, j) => j !== i); }
  function removeDated(i: number) { dated = dated?.filter((_, j) => j !== i); }
  function addRow() {
    const last = rows[rows.length - 1];
    rows = [...rows, { weekday: last ? Math.min(6, last.weekday + 1) : 0, start: last?.start ?? "09:00", end: last?.end ?? "17:00", label: last?.label ?? "", color: last?.color ?? "slate" }];
  }
  function addShift() {
    if (mode === "weekly" && !shiftMask) { shiftError = "Pick at least one day."; return; }
    if (mode === "date" && !pickedDate) { shiftError = "Type a date such as 16th, 16 Dec or 16/12."; return; }
    if (!shiftLabel.trim()) { shiftError = "Enter a label."; return; }
    if (shiftStart === shiftEnd) { shiftError = "End time must differ from the start time."; return; }
    shiftError = null;
    if (mode === "date" && pickedDate) {
      const e = { eventId: null, date: pickedDate, start: shiftStart, end: shiftEnd, label: shiftLabel.trim(), color: shiftColor };
      dated = [...(dated ?? []), e].sort((a, b) => a.date.localeCompare(b.date) || a.start.localeCompare(b.start));
      dateText = "";
      return;
    }
    rows = [...rows, ...shiftBlocks(shiftMask, shiftStart, shiftEnd, shiftLabel, shiftColor)];
    shiftMask = 0;
  }
  // The native picker needs a user gesture; WebViews without showPicker() get focus instead.
  function openPicker() {
    if (!picker) return;
    picker.value = pickedDate ?? todayString();
    try { picker.showPicker(); } catch { picker.focus(); }
  }
</script>

<div class="blk-editor">
  {#if rows.length === 0}
    <p class="muted small">No weekly events yet. Add an event below or add rows one at a time.</p>
  {:else}
    <ul class="blk-rows" aria-label="Events">
      {#each rows as r, i (i)}
        <li class="blk-row" class:invalid={errors[i]}>
          <select aria-label="Day" value={String(r.weekday)} onchange={(e) => update(i, { weekday: Number(e.currentTarget.value) })}>
            {#each WEEKDAY_LONG as d, wd (wd)}<option value={String(wd)}>{d}</option>{/each}
          </select>
          <input type="time" aria-label="Start" value={r.start} oninput={(e) => update(i, { start: e.currentTarget.value })} />
          <span class="muted">–</span>
          <input type="time" aria-label="End" value={r.end} oninput={(e) => update(i, { end: e.currentTarget.value })} />
          <input type="text" aria-label="Label" placeholder="Label" maxlength={LABEL_MAX} value={r.label} oninput={(e) => update(i, { label: e.currentTarget.value })} />
          <select class="blk-color" aria-label="Colour" value={r.color ?? "slate"} style:--swatch={eventColor(r.color).swatch} style:--edge={eventColor(r.color).edge}
            onchange={(e) => update(i, { color: e.currentTarget.value as EventColor })}>
            {#each EVENT_COLORS as c (c.value)}<option value={c.value}>{c.label}</option>{/each}
          </select>
          <button type="button" class="icon-btn" aria-label="Remove event" title="Remove" onclick={() => remove(i)}><LineIcon name="trash" size={14} /></button>
          {#if errors[i]}<p class="field-error blk-msg" role="alert">{errors[i]}</p>
          {:else if isOvernight(r.start, r.end)}<p class="muted small blk-msg">Ends the next day (overnight).</p>{/if}
        </li>
      {/each}
    </ul>
  {/if}
  <button type="button" class="btn btn-sm" onclick={addRow}><LineIcon name="plus" size={14} /> Add row</button>

  {#if dated?.length}
    <ul class="blk-rows blk-dated" aria-label="One-off events">
      {#each dated as e, i (i)}
        <li class="blk-row">
          <span class="blk-dated-swatch" style:--swatch={eventColor(e.color).swatch} style:--edge={eventColor(e.color).edge}></span>
          <span class="blk-dated-date">{formatDayPreview(e.date)}</span>
          <span class="muted">{formatHm(e.start)}–{formatHm(e.end)}</span>
          <span class="blk-dated-label">{e.label}</span>
          <button type="button" class="icon-btn" aria-label="Remove {e.label} on {formatDayPreview(e.date)}" title="Remove" onclick={() => removeDated(i)}><LineIcon name="trash" size={14} /></button>
        </li>
      {/each}
    </ul>
  {/if}

  <fieldset class="blk-shift">
    <legend>Add event</legend>
    {#if dated}
      <SegmentedControl label="Repeat" size="sm" value={mode} onchange={(v) => { mode = v; shiftError = null; }}
        options={[{ value: "weekly", label: "Weekly" }, { value: "date", label: "On a date", title: "A one-off event, such as an exam" }]} />
    {/if}
    {#if mode === "weekly"}
      <div class="blk-days" role="group" aria-label="Event days">
        {#each WEEKDAY_SHORT as d, wd (wd)}
          <label class="blk-day"><input type="checkbox" checked={(shiftMask & (1 << wd)) !== 0} onchange={() => (shiftMask ^= 1 << wd)} aria-label={WEEKDAY_LONG[wd]} />{d}</label>
        {/each}
      </div>
    {:else}
      <div class="blk-date-row">
        <input type="text" class="blk-date" aria-label="Event date" placeholder="e.g. 16th, 16 Dec, 16/12" bind:value={dateText}
          aria-describedby="blk-date-preview" onkeydown={(e) => { if (e.key === "Enter") { e.preventDefault(); addShift(); } }} />
        <span class="blk-picker-wrap">
          <button type="button" class="icon-btn" aria-label="Pick a date" title="Pick a date" onclick={openPicker}><LineIcon name="calendar" size={14} /></button>
          <input type="date" class="blk-picker" tabindex="-1" aria-hidden="true" bind:this={picker} onchange={(e) => (dateText = e.currentTarget.value)} />
        </span>
        <span id="blk-date-preview" class="small" class:muted={!dateText.trim() || pickedDate} class:field-error={dateText.trim() && !pickedDate} aria-live="polite">
          {#if pickedDate}{formatDayPreview(pickedDate)}{:else if dateText.trim()}Couldn't read that date.{/if}
        </span>
      </div>
    {/if}
    <div class="blk-shift-row">
      <input type="time" aria-label="Event start" bind:value={shiftStart} />
      <span class="muted">–</span>
      <input type="time" aria-label="Event end" bind:value={shiftEnd} />
      <input type="text" aria-label="Event label" placeholder={mode === "date" ? "e.g. Exam" : "e.g. Work"} maxlength={LABEL_MAX} bind:value={shiftLabel} />
      <div class="blk-swatches" role="radiogroup" aria-label="Event colour">
        {#each EVENT_COLORS as c (c.value)}
          <button type="button" class="blk-swatch" role="radio" aria-checked={shiftColor === c.value} aria-label={c.label} title={c.label}
            style:--swatch={c.swatch} style:--edge={c.edge} onclick={() => (shiftColor = c.value)}></button>
        {/each}
      </div>
      <button type="button" class="btn btn-sm" onclick={addShift}>Add event</button>
    </div>
    {#if shiftError}<p class="field-error" role="alert">{shiftError}</p>
    {:else if isOvernight(shiftStart, shiftEnd)}<p class="muted small">Ends the next day (overnight).</p>{/if}
  </fieldset>
</div>
