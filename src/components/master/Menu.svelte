<!-- Compact popup menu (button + role="menu"). Arrow keys move, Esc closes. -->
<script lang="ts" module>
  export interface MenuItem { label: string; onselect: () => void; danger?: boolean; disabled?: boolean }
</script>

<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    label,
    items,
    button = undefined,
    heading = undefined,
    align = "right",
    btnClass = "btn btn-sm",
  }: {
    label: string;
    items: MenuItem[];
    button?: Snippet;
    heading?: string;
    align?: "left" | "right";
    btnClass?: string;
  } = $props();

  let open = $state(false);
  let root: HTMLSpanElement;
  let trigger: HTMLButtonElement;

  function itemsEls() { return Array.from(root.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not([disabled])')); }

  function toggle(e: MouseEvent) {
    e.stopPropagation();
    open = !open;
    if (open) queueMicrotask(() => itemsEls()[0]?.focus());
  }

  function close(refocus = true) {
    open = false;
    if (refocus) trigger?.focus();
  }

  function onkeydown(e: KeyboardEvent) {
    if (!open) return;
    const els = itemsEls();
    const i = els.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "Escape") { e.stopPropagation(); e.preventDefault(); close(); }
    else if (e.key === "ArrowDown") { e.preventDefault(); els[(i + 1) % els.length]?.focus(); }
    else if (e.key === "ArrowUp") { e.preventDefault(); els[(i - 1 + els.length) % els.length]?.focus(); }
    else if (e.key === "Tab") close(false);
  }

  function onfocusout(e: FocusEvent) {
    if (open && !root.contains(e.relatedTarget as Node | null)) open = false;
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<span class="menu" bind:this={root} {onkeydown} {onfocusout}>
  <button type="button" class={btnClass} aria-haspopup="menu" aria-expanded={open} aria-label={button ? label : undefined} bind:this={trigger} onclick={toggle}>
    {#if button}{@render button()}{:else}{label}{/if}
  </button>
  {#if open}
    <div class="menu-list" class:menu-left={align === "left"} role="menu" aria-label={label}>
      {#if heading}<div class="menu-heading" role="presentation">{heading}</div>{/if}
      {#each items as it (it.label)}
        <button
          type="button" role="menuitem" class="menu-item" class:danger={it.danger} disabled={it.disabled}
          onclick={(e) => { e.stopPropagation(); close(); it.onselect(); }}
        >{it.label}</button>
      {/each}
    </div>
  {/if}
</span>
