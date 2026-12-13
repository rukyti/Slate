<!--
  In-page fallback for context menus (see menu.svelte.ts). Mount once per window.
  Keyboard: arrows move, Enter/Space activates, ArrowRight/Left open/close submenus, Escape closes.
-->
<script lang="ts">
  import { tick } from "svelte";
  import Icon from "../Icon.svelte";
  import { fallbackMenu, type MenuAction, type MenuEntry } from "./menu.svelte";

  let el: HTMLDivElement | undefined = $state();
  let openSub = $state<number | null>(null);
  let pos = $state({ x: 0, y: 0 });

  const m = $derived(fallbackMenu.current);

  $effect(() => {
    if (!m) return;
    openSub = null;
    pos = { x: m.x, y: m.y };
    void tick().then(() => {
      if (!el) return;
      // Keep the menu inside the window.
      const r = el.getBoundingClientRect();
      const maxX = window.innerWidth - r.width - 4;
      const maxY = window.innerHeight - r.height - 4;
      pos = { x: Math.max(4, Math.min(m.x, maxX)), y: Math.max(4, Math.min(m.y, maxY)) };
      el.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
    });
  });

  function activate(e: MenuAction) {
    fallbackMenu.close();
    e.action?.();
  }

  function items(): HTMLButtonElement[] {
    return el ? [...el.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")] : [];
  }

  function onkeydown(ev: KeyboardEvent) {
    const list = items();
    const i = list.indexOf(document.activeElement as HTMLButtonElement);
    if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
      ev.preventDefault();
      const d = ev.key === "ArrowDown" ? 1 : -1;
      list[(i + d + list.length) % list.length]?.focus();
    } else if (ev.key === "Escape") {
      ev.preventDefault();
      ev.stopPropagation();
      fallbackMenu.close();
    } else if (ev.key === "Tab") {
      ev.preventDefault();
      fallbackMenu.close();
    } else if (ev.key === "ArrowLeft" && openSub !== null) {
      ev.preventDefault();
      const idx = openSub;
      openSub = null;
      void tick().then(() => el?.querySelector<HTMLButtonElement>(`[data-sub="${idx}"]`)?.focus());
    }
  }

  function toggleSub(i: number, focusFirst = false) {
    openSub = openSub === i ? null : i;
    if (focusFirst && openSub === i) void tick().then(() => el?.querySelector<HTMLButtonElement>(`[data-parent="${i}"]`)?.focus());
  }
</script>

{#snippet entry(e: MenuEntry, i: number, parent: number | null)}
  {#if e === "separator"}
    <div class="pm-sep" role="separator"></div>
  {:else if e.items}
    <button
      type="button" class="pm-item" role="menuitem" aria-haspopup="menu" aria-expanded={openSub === i}
      data-sub={i} disabled={e.enabled === false}
      onclick={() => toggleSub(i)}
      onkeydown={(ev) => { if (ev.key === "ArrowRight") { ev.preventDefault(); toggleSub(i, true); } }}
    >
      <span class="pm-check"></span><span class="pm-text">{e.text}</span>
      <span class="pm-chev" class:open={openSub === i}><Icon name="chevronRight" size={12} /></span>
    </button>
    {#if openSub === i}
      <div class="pm-sub" role="menu" aria-label={e.text}>
        {#each e.items as c, j (j)}{@render entry(c, j, i)}{/each}
      </div>
    {/if}
  {:else}
    <button
      type="button" class="pm-item" role={e.checked !== undefined ? "menuitemcheckbox" : "menuitem"}
      aria-checked={e.checked !== undefined ? e.checked : undefined}
      data-parent={parent ?? undefined}
      disabled={e.enabled === false}
      onclick={() => activate(e)}
    >
      <span class="pm-check">{#if e.checked}<Icon name="check" size={12} stroke={2.25} />{/if}</span>
      <span class="pm-text">{e.text}</span>
    </button>
  {/if}
{/snippet}

{#if m}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="pm-backdrop" onpointerdown={() => fallbackMenu.close(false)} oncontextmenu={(e) => { e.preventDefault(); fallbackMenu.close(false); }}></div>
  <div class="pm" role="menu" tabindex="-1" bind:this={el} style:left="{pos.x}px" style:top="{pos.y}px" {onkeydown}>
    {#each m.entries as e, i (i)}{@render entry(e, i, null)}{/each}
  </div>
{/if}

<style>
  .pm-backdrop { position: fixed; inset: 0; z-index: 90; }
  .pm {
    position: fixed;
    z-index: 91;
    min-width: 168px;
    max-width: calc(100vw - 8px);
    max-height: calc(100vh - 8px);
    overflow-y: auto;
    padding: 4px;
    border-radius: 6px;
    background: var(--menu-bg, #fbfbfa);
    color: var(--menu-fg, #1f1f1f);
    border: 1px solid var(--menu-border, rgba(0, 0, 0, 0.14));
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.16);
    font-size: 0.92em;
  }
  .pm-item {
    display: flex; align-items: center; gap: 6px; width: 100%;
    border: 0; background: transparent; color: inherit; text-align: left;
    padding: 4px 8px 4px 4px; border-radius: 4px; line-height: 1.35;
  }
  .pm-item:hover:not(:disabled), .pm-item:focus-visible { background: var(--menu-hover, rgba(0, 0, 0, 0.07)); }
  .pm-item:focus-visible { outline: 2px solid var(--menu-fg, #1f1f1f); outline-offset: -2px; }
  .pm-item:disabled { opacity: 0.45; }
  .pm-check { width: 14px; display: inline-flex; justify-content: center; flex: none; }
  .pm-text { flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .pm-chev { display: inline-flex; opacity: 0.6; transition: transform var(--dur, 120ms) var(--ease, ease); }
  .pm-chev.open { transform: rotate(90deg); }
  .pm-sub { padding-left: 12px; }
  .pm-sep { height: 1px; margin: 4px 6px; background: var(--menu-border, rgba(0, 0, 0, 0.12)); }
</style>
