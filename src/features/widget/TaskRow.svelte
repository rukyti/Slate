<!--
  One occurrence row on the sticky widget. The row itself is the focus stop and acts as the
  checkbox for assistive tech (Space toggles); the drawn square box is a pointer target.
  Status by fill: solid = completed, checker = missed, dots = skipped, outline = open.
  Keys: Space toggle, Enter/F2 edit, Delete archive, ContextMenu/Shift+F10 menu, Alt+Up/Down move.
  Styles live in styles/widget.css.
-->
<script lang="ts">
  import type { Occurrence } from "../../types";
  import LineIcon from "../../components/LineIcon.svelte";
  import { settings } from "../../stores/settings.svelte";
  import { setFormatPrefs } from "../../utils/format";
  import { occurrenceChips } from "./occurrenceMeta";
  import { seriousConflicts } from "../schedule/scheduleModel";

  let {
    occ,
    reorderable = false,
    dragging = false,
    ontoggle,
    onedit,
    onmenu,
    onarchive,
    onmove,
    onhandle,
  }: {
    occ: Occurrence;
    reorderable?: boolean;
    dragging?: boolean;
    ontoggle: (o: Occurrence) => void;
    onedit: (o: Occurrence) => void;
    onmenu: (o: Occurrence, x: number, y: number) => void;
    onarchive: (o: Occurrence) => void;
    onmove?: (o: Occurrence, delta: -1 | 1) => void;
    onhandle?: (o: Occurrence, e: PointerEvent) => void;
  } = $props();

  const completed = $derived(occ.state === "completed");
  const resolved = $derived(completed || occ.state === "skipped" || occ.state === "missed" || occ.state === "cancelled");
  const chips = $derived.by(() => {
    // Re-derive when the time/date format setting changes (format prefs are module state).
    const g = settings.value?.general;
    if (g) setFormatPrefs({ time: g.timeFormat, date: g.dateFormat });
    return occurrenceChips(occ, { resetTime: g?.dailyResetTime });
  });
  /** Short time readouts sit on the title line; everything else goes on a second line. */
  const inline = $derived(chips.filter((c) => c.kind === "time" || c.kind === "delayed"));
  const extra = $derived(chips.filter((c) => c.kind !== "time" && c.kind !== "delayed"));
  const conflictText = $derived(
    completed || resolved ? "" : seriousConflicts(occ.conflicts).map((c) => c.message).join("\n"),
  );
  const metaId = $derived(`row-meta-${occ.id}`);
  const inlineId = $derived(`row-time-${occ.id}`);
  const prioId = $derived(`row-prio-${occ.id}`);
  const prio = $derived(
    occ.priority === "urgent" ? { text: "!!", title: "Urgent" } : occ.priority === "high" ? { text: "!", title: "High priority" } : null,
  );
  const describedBy = $derived(
    [inline.length ? inlineId : "", prio ? prioId : "", extra.length ? metaId : ""].filter(Boolean).join(" ") || undefined,
  );

  /** "Delayed to Sat 21:00" -> "Sat 21:00" (or "21:00" when that is today) for the compact readout. */
  function shortTime(text: string, kind: string) {
    if (kind !== "delayed") return text;
    const rest = text.replace(/^Delayed to /, "");
    const today = new Date().toLocaleDateString(undefined, { weekday: "short" });
    return rest.startsWith(`${today} `) ? rest.slice(today.length + 1) : rest;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.target !== e.currentTarget) return;
    if (e.key === " " || e.key === "Spacebar") {
      e.preventDefault();
      if (occ.state !== "skipped") ontoggle(occ);
    } else if (e.key === "Enter" || e.key === "F2") {
      e.preventDefault();
      onedit(occ);
    } else if (e.key === "Delete") {
      e.preventDefault();
      onarchive(occ);
    } else if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) {
      e.preventDefault();
      const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
      onmenu(occ, r.left + 24, r.top + r.height / 2);
    } else if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown") && reorderable && onmove) {
      e.preventDefault();
      onmove(occ, e.key === "ArrowUp" ? -1 : 1);
    } else if (!e.altKey && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
      // Arrow keys also move between rows (Tab works too).
      const rows = [...document.querySelectorAll<HTMLElement>(".row[data-row-id]")];
      const i = rows.indexOf(e.currentTarget as HTMLElement);
      const next = rows[i + (e.key === "ArrowDown" ? 1 : -1)];
      if (next) { e.preventDefault(); next.focus(); }
    }
  }

  function oncontextmenu(e: MouseEvent) {
    e.preventDefault();
    (e.currentTarget as HTMLElement).focus();
    onmenu(occ, e.clientX, e.clientY);
  }

  function onCheckClick(e: MouseEvent) {
    e.stopPropagation();
    if (occ.state !== "skipped") ontoggle(occ);
  }
</script>

<div
  class="row prio-{occ.priority} state-{occ.state}"
  class:completed
  class:resolved
  class:skipped={occ.state === "skipped"}
  class:overdue={!resolved && (occ.isOverdue || occ.state === "overdue")}
  class:dragging
  data-row-id={occ.id}
  role="checkbox"
  aria-checked={completed}
  aria-label={occ.title}
  aria-describedby={describedBy}
  tabindex="0"
  {onkeydown}
  {oncontextmenu}
  ondblclick={() => onedit(occ)}
>
  {#if reorderable && onhandle}
    <span
      class="handle" aria-hidden="true" title="Drag to reorder"
      onpointerdown={(e) => onhandle(occ, e)}
      onpointermove={(e) => onhandle(occ, e)}
      onpointerup={(e) => onhandle(occ, e)}
      onpointercancel={(e) => onhandle(occ, e)}
    ><LineIcon name="grip" size={10} /></span>
  {/if}
  <span
    class="check" class:on={completed} aria-hidden="true" data-testid="row-check"
    title={occ.state === "skipped" ? "Skipped" : occ.state === "missed" ? "Missed" : completed ? "Mark incomplete" : "Mark complete"}
    onclick={onCheckClick}
    ondblclick={(e) => e.stopPropagation()}
  >
    {#if completed}<LineIcon name="check" size={10} />{/if}
  </span>
  <span class="body">
    <span class="title-line">
      <span class="title" title={occ.title}>{occ.title}</span>
      {#if conflictText}
        <span class="conflict" role="img" aria-label="Schedule conflict: {conflictText}" title={conflictText} data-testid="row-conflict"><LineIcon name="alert" size={11} /></span>
      {/if}
      {#if prio}
        <span class="prio" id={prioId} title={prio.title}><span aria-hidden="true">{prio.text}</span><span class="sr-only">{prio.title}</span></span>
      {/if}
      {#if inline.length}
        <span class="time" id={inlineId}>
          {#each inline as c (c.kind)}
            <span class="time-chip chip-{c.kind}" title={c.title ? `${c.text} (${c.title})` : c.text}>
              {#if c.kind === "delayed"}<LineIcon name="hourglass" size={9} /><span class="sr-only">Delayed to </span>{/if}{shortTime(c.text, c.kind)}
            </span>
          {/each}
        </span>
      {/if}
    </span>
    {#if extra.length}
      <span class="chips" id={metaId}>
        {#each extra as c (c.kind)}
          <span class="chip chip-{c.kind}" title={c.title}>{c.text}</span>
        {/each}
      </span>
    {/if}
  </span>
</div>
