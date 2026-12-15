<!--
  Small accessible modal: focus moves in on open, Tab is trapped, Esc and the close
  button call onclose, focus returns to the previously focused element on close.
  variant="sheet" docks it to the right edge (task editor).
-->
<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { focusables, trapTab } from "../../utils/focus";
  import LineIcon from "../LineIcon.svelte";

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

  onMount(() => {
    const prev = document.activeElement as HTMLElement | null;
    const auto = box.querySelector<HTMLElement>("[data-autofocus], [autofocus]");
    (auto ?? focusables(box).find((el) => !el.classList.contains("dlg-close")) ?? box).focus();
    return () => { if (prev && document.contains(prev)) prev.focus(); };
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      e.preventDefault();
      onclose();
    } else {
      trapTab(e, box);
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
      <button type="button" class="icon-btn dlg-close" aria-label="Close" onclick={onclose}><LineIcon name="close" size={16} /></button>
    </header>
    <div class="dlg-body">{@render children()}</div>
    {#if footer}<footer class="dlg-foot">{@render footer()}</footer>{/if}
  </div>
</div>
