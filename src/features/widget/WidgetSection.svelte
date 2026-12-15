<!--
  The task list of the selected tab (Today / This week / This month): overdue group, rows,
  inline edit slots and pointer-based drag reordering (the dragged row is drawn lifted under the
  pointer, its place stays ghosted, a line marks the drop slot). Styles live in styles/widget.css.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { tick } from "svelte";
  import type { Occurrence, Section, WidgetSection } from "../../types";
  import LineIcon from "../../components/LineIcon.svelte";
  import TaskRow from "./TaskRow.svelte";
  import { insertionIndex, moveAmongVisible, slotToIndex } from "./reorder";
  import { SECTION_LABELS } from "./tabs";

  let {
    data,
    showCompleted,
    editingId = null,
    editor = undefined,
    onreorder,
    ontoggle,
    onedit,
    onmenu,
    onarchive,
  }: {
    data: WidgetSection;
    showCompleted: boolean;
    editingId?: number | null;
    editor?: Snippet<[Occurrence]>;
    onreorder: (s: Section, orderedOccurrenceIds: number[]) => void;
    ontoggle: (o: Occurrence) => void;
    onedit: (o: Occurrence) => void;
    onmenu: (o: Occurrence, x: number, y: number) => void;
    onarchive: (o: Occurrence) => void;
  } = $props();

  const EMPTY: Record<Section, string> = { daily: "Nothing for today", weekly: "Nothing this week", monthly: "Nothing this month" };
  const DRAG_THRESHOLD = 4;

  let overdueOpen = $state(false);
  let listEl: HTMLDivElement | undefined = $state();
  let drag = $state<{
    id: number; from: number; startY: number; active: boolean; slot: number; lineY: number;
    /** Pointer offset inside the row at pointerdown, and the lifted row's top (list coords). */
    grabY: number; liftY: number;
  } | null>(null);

  const visible = $derived(showCompleted ? data.items : data.items.filter((o) => o.state !== "completed"));
  const visibleOverdue = $derived(showCompleted ? data.overdue : data.overdue.filter((o) => o.state !== "completed"));
  const dragged = $derived(drag?.active ? visible.find((o) => o.id === drag?.id) : undefined);

  function rowRects(): DOMRect[] {
    if (!listEl) return [];
    return [...listEl.querySelectorAll<HTMLElement>(":scope > .row[data-row-id]")].map((r) => r.getBoundingClientRect());
  }

  function commitMove(from: number, to: number) {
    if (from === to) return;
    const allIds = data.items.map((o) => o.id);
    const visIds = visible.map((o) => o.id);
    onreorder(data.section, moveAmongVisible(allIds, visIds, from, to));
  }

  function onhandle(o: Occurrence, e: PointerEvent) {
    const el = e.currentTarget as HTMLElement;
    if (e.type === "pointerdown") {
      if (e.button !== 0 || editingId != null) return;
      e.preventDefault();
      e.stopPropagation();
      el.setPointerCapture?.(e.pointerId);
      const rowTop = el.closest(".row")?.getBoundingClientRect().top ?? e.clientY;
      drag = {
        id: o.id, from: visible.findIndex((x) => x.id === o.id), startY: e.clientY, active: false, slot: -1, lineY: 0,
        grabY: e.clientY - rowTop, liftY: 0,
      };
    } else if (e.type === "pointermove" && drag) {
      if (!drag.active && Math.abs(e.clientY - drag.startY) < DRAG_THRESHOLD) return;
      drag.active = true;
      const rects = rowRects();
      if (!rects.length || !listEl) return;
      const slot = insertionIndex(rects.map((r) => r.top + r.height / 2), e.clientY);
      const top = listEl.getBoundingClientRect().top;
      drag.slot = slot;
      drag.lineY = (slot < rects.length ? rects[slot].top : rects[rects.length - 1].bottom) - top;
      drag.liftY = e.clientY - drag.grabY - top;
      // Keep the pointer in view inside the scrolling list without any timers.
      const scroller = listEl.closest(".scroll");
      if (scroller) {
        const s = scroller.getBoundingClientRect();
        if (e.clientY < s.top + 16) scroller.scrollTop -= 8;
        else if (e.clientY > s.bottom - 16) scroller.scrollTop += 8;
      }
    } else if (e.type === "pointerup" || e.type === "pointercancel") {
      const d = drag;
      drag = null;
      el.releasePointerCapture?.(e.pointerId);
      if (d && d.active && e.type === "pointerup" && d.slot >= 0 && d.from >= 0) {
        commitMove(d.from, slotToIndex(d.from, d.slot));
      }
    }
  }

  async function onmove(o: Occurrence, delta: -1 | 1) {
    const from = visible.findIndex((x) => x.id === o.id);
    const to = from + delta;
    if (from < 0 || to < 0 || to >= visible.length) return;
    commitMove(from, to);
    await tick();
    listEl?.querySelector<HTMLElement>(`[data-row-id="${o.id}"]`)?.focus();
  }
</script>

{#if visibleOverdue.length}
  <button type="button" class="overdue-toggle" aria-expanded={overdueOpen} onclick={() => (overdueOpen = !overdueOpen)}>
    <span class="overdue-mark" aria-hidden="true"></span>
    <span class="overdue-text">{visibleOverdue.length} overdue from earlier</span>
    <LineIcon name={overdueOpen ? "chevronUp" : "chevronDown"} size={10} />
  </button>
  {#if overdueOpen}
    <div class="list overdue-list" role="group" aria-label="Overdue from earlier">
      {#each visibleOverdue as o (o.id)}
        {#if editingId === o.id && editor}
          <div class="edit-slot">{@render editor(o)}</div>
        {:else}
          <TaskRow occ={o} {ontoggle} {onedit} {onmenu} {onarchive} />
        {/if}
      {/each}
    </div>
  {/if}
{/if}

<div class="list" role="group" aria-label={SECTION_LABELS[data.section]} bind:this={listEl}>
  {#each visible as o (o.id)}
    {#if editingId === o.id && editor}
      <div class="edit-slot">{@render editor(o)}</div>
    {:else}
      <TaskRow
        occ={o} reorderable={visible.length > 1} dragging={drag?.active === true && drag.id === o.id}
        {ontoggle} {onedit} {onmenu} {onarchive} {onmove} {onhandle}
      />
    {/if}
  {/each}
  {#if drag?.active && drag.slot >= 0}
    <div class="drop-line" style:top="{drag.lineY}px" aria-hidden="true"></div>
  {/if}
  {#if drag?.active && dragged}
    <div class="lifted" class:completed={dragged.state === "completed"} style:top="{drag.liftY}px" aria-hidden="true">
      <LineIcon name="grip" size={10} />
      <span class="check" class:on={dragged.state === "completed"}>{#if dragged.state === "completed"}<LineIcon name="check" size={10} />{/if}</span>
      <span class="title">{dragged.title}</span>
    </div>
  {/if}
  {#if !visible.length && !visibleOverdue.length}
    <p class="empty">{data.items.length ? "All done" : EMPTY[data.section]}</p>
  {/if}
</div>
