<!--
  The "···" menu of a sticky note: colour swatches, Always on top, Convert selection to task
  (with a Today / This week / This month picker), Open dashboard, Open notes library, Archive note. It is drawn
  inside the note window (not a native menu) so the swatches can be shown; it stays within the
  window and scrolls when the note is small. Arrow keys move, Escape closes.
-->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import type { NoteColor, Section } from "../../types";
  import { moveFocus } from "../../utils/focus";
  import { NOTE_COLOR_ORDER, NOTE_COLORS } from "./colors";

  let { color, alwaysOnTop, selection, onclose, oncolor, ontop, onconvert, ondashboard, onlibrary, onarchive }: {
    color: NoteColor;
    alwaysOnTop: boolean;
    /** Text selected in the note when the menu opened ("" = none). */
    selection: string;
    onclose: (restoreFocus: boolean) => void;
    oncolor: (c: NoteColor) => void;
    ontop: () => void;
    onconvert: (section: Section) => void;
    ondashboard: () => void;
    onlibrary: () => void;
    onarchive: () => void;
  } = $props();

  const SECTIONS: { id: Section; label: string }[] = [
    { id: "daily", label: "Today" },
    { id: "weekly", label: "This week" },
    { id: "monthly", label: "This month" },
  ];

  let el: HTMLDivElement | undefined = $state();
  let converting = $state(false);

  onMount(() => {
    el?.querySelector<HTMLButtonElement>("[aria-checked='true'][data-swatch], button:not(:disabled)")?.focus();
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp" || ((e.key === "ArrowRight" || e.key === "ArrowLeft") && (document.activeElement as HTMLElement)?.dataset.swatch)) {
      e.preventDefault();
      if (el) moveFocus([...el.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")], e.key === "ArrowDown" || e.key === "ArrowRight" ? 1 : -1);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onclose(true);
    } else if (e.key === "Tab") {
      e.preventDefault();
      onclose(true);
    }
  }

  async function toggleConvert() {
    converting = !converting;
    if (converting) { await tick(); el?.querySelector<HTMLButtonElement>("[data-section]")?.focus(); }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="nm-backdrop" onpointerdown={() => onclose(false)}></div>
<div class="nm" role="menu" aria-label="Note menu" tabindex="-1" bind:this={el} {onkeydown}>
  <div class="nm-swatches" role="group" aria-label="Colour">
    {#each NOTE_COLOR_ORDER as c (c)}
      <button
        type="button" class="nm-swatch" role="menuitemradio" data-swatch={c}
        aria-checked={c === color} aria-label={NOTE_COLORS[c].label} title={NOTE_COLORS[c].label}
        style:background={NOTE_COLORS[c].bar} style:color={NOTE_COLORS[c].fg}
        onclick={() => oncolor(c)}
      >{#if c === color}<svg viewBox="0 0 7 7" width="10" height="10" shape-rendering="crispEdges" fill="currentColor" aria-hidden="true"><path d="M5 1h1v1H5zM4 2h1v1H4zM1 3h1v1H1zM3 3h1v1H3zM2 4h1v1H2z" /></svg>{/if}</button>
    {/each}
  </div>
  <div class="nm-sep" role="separator"></div>
  <button type="button" class="nm-item" role="menuitemcheckbox" aria-checked={alwaysOnTop} onclick={ontop}>
    <span class="nm-check" aria-hidden="true">{alwaysOnTop ? "✓" : ""}</span><span class="nm-text">Always on top</span>
  </button>
  <button
    type="button" class="nm-item" role="menuitem" aria-haspopup="menu" aria-expanded={converting}
    disabled={!selection} title={selection ? undefined : "Select some text in the note first"}
    onclick={toggleConvert}
  >
    <span class="nm-check" aria-hidden="true"></span><span class="nm-text">Convert selection to task</span>
    <span class="nm-chev" aria-hidden="true">{converting ? "▾" : "▸"}</span>
  </button>
  {#if converting && selection}
    <div class="nm-sub" role="group" aria-label="Add the task to">
      {#each SECTIONS as s (s.id)}
        <button type="button" class="nm-item nm-subitem" role="menuitem" data-section={s.id} onclick={() => onconvert(s.id)}>
          <span class="nm-text">{s.label}</span>
        </button>
      {/each}
    </div>
  {/if}
  <div class="nm-sep" role="separator"></div>
  <button type="button" class="nm-item" role="menuitem" onclick={ondashboard}>
    <span class="nm-check" aria-hidden="true"></span><span class="nm-text">Open dashboard</span>
  </button>
  <button type="button" class="nm-item" role="menuitem" onclick={onlibrary}>
    <span class="nm-check" aria-hidden="true"></span><span class="nm-text">Open notes library</span>
  </button>
  <button type="button" class="nm-item" role="menuitem" onclick={onarchive}>
    <span class="nm-check" aria-hidden="true"></span><span class="nm-text">Archive note</span>
  </button>
</div>
