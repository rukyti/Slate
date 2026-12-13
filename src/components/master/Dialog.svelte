<!--
  Small accessible modal: focus moves in on open, Tab is trapped, Esc and the close
  button call onclose, focus returns to the previously focused element on close.
  variant="sheet" docks it to the right edge (task editor).
-->
<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import Icon from "../Icon.svelte";

  let {
    title,
    onclose,
    children,
    footer = undefined,
    variant = "modal",
    width = undefined,
    role = "dialog",
  }: {
    title: string;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
    variant?: "modal" | "sheet";
    width?: number;
    role?: "dialog" | "alertdialog";
  } = $props();

  const id = `dlg-${Math.random().toString(36).slice(2, 9)}`;
  let box: HTMLDivElement;

  const FOCUSABLE = 'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

  function focusables(): HTMLElement[] {
    return Array.from(box.querySelectorAll<HTMLElement>(FOCUSABLE)).filter((el) => !el.hasAttribute("data-skip-focus"));
  }

  onMount(() => {
    const prev = document.activeElement as HTMLElement | null;
    const auto = box.querySelector<HTMLElement>("[data-autofocus], [autofocus]");
    const list = focusables();
    (auto ?? list.find((el) => !el.classList.contains("dlg-close")) ?? box).focus();
    return () => { if (prev && document.contains(prev)) prev.focus(); };
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      e.preventDefault();
      onclose();
    } else if (e.key === "Tab") {
      const list = focusables();
      if (list.length === 0) { e.preventDefault(); return; }
      const first = list[0], last = list[list.length - 1];
      if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
      else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
    }
  }
</script>

<div class="dlg-backdrop" class:sheet={variant === "sheet"} role="presentation" onmousedown={(e) => { if (e.target === e.currentTarget) onclose(); }}>
  <div
    class="dlg" class:dlg-sheet={variant === "sheet"}
    {role} aria-modal="true" aria-labelledby={id} tabindex="-1"
    style:width={width ? `${width}px` : undefined}
    bind:this={box} {onkeydown}
  >
    <header class="dlg-head">
      <h2 {id}>{title}</h2>
      <button type="button" class="icon-btn dlg-close" aria-label="Close" onclick={onclose}><Icon name="close" /></button>
    </header>
    <div class="dlg-body">{@render children()}</div>
    {#if footer}<footer class="dlg-foot">{@render footer()}</footer>{/if}
  </div>
</div>
