<!--
  Small modal dialog drawn inside the window (the widget is too small for native dialogs to feel
  right). Focus moves into the dialog, Tab is contained, Escape closes, focus returns on close.
-->
<script lang="ts">
  import type { Snippet } from "svelte";

  let { title, onclose, children, role = "dialog" }: {
    title: string;
    onclose: () => void;
    children: Snippet;
    role?: "dialog" | "alertdialog";
  } = $props();

  let el: HTMLDivElement | undefined = $state();
  const uid = Math.random().toString(36).slice(2, 8);

  $effect(() => {
    const prev = document.activeElement as HTMLElement | null;
    const first = el?.querySelector<HTMLElement>("[data-autofocus], input, textarea, select, button");
    first?.focus();
    return () => { if (prev?.isConnected) prev.focus(); };
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    } else if (e.key === "Tab" && el) {
      const f = [...el.querySelectorAll<HTMLElement>("input, textarea, select, button:not(:disabled), [tabindex='0']")];
      if (!f.length) return;
      const i = f.indexOf(document.activeElement as HTMLElement);
      if (e.shiftKey && i <= 0) { e.preventDefault(); f[f.length - 1].focus(); }
      else if (!e.shiftKey && i === f.length - 1) { e.preventDefault(); f[0].focus(); }
    }
  }
</script>

<div class="sd-scrim" aria-hidden="true" onpointerdown={onclose}></div>
<div class="sd" {role} aria-modal="true" aria-labelledby="sd-{uid}" tabindex="-1" bind:this={el} {onkeydown}>
  <h2 class="sd-title" id="sd-{uid}">{title}</h2>
  {@render children()}
</div>

<style>
  .sd-scrim { position: absolute; inset: 0; z-index: 70; background: var(--scrim, rgba(0, 0, 0, 0.18)); }
  .sd {
    position: absolute;
    z-index: 71;
    left: 10px; right: 10px; top: 50%;
    transform: translateY(-50%);
    max-height: calc(100% - 20px);
    overflow-y: auto;
    padding: 12px;
    border-radius: 6px;
    background: var(--dialog-bg, #fbfbfa);
    color: var(--fg, #1f1f1f);
    border: 1px solid var(--border, rgba(0, 0, 0, 0.14));
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.18);
    animation: sd-in var(--dur, 120ms) var(--ease, ease);
  }
  .sd-title { margin: 0 0 8px; font-size: 1em; font-weight: 600; }
  @keyframes sd-in { from { opacity: 0; } to { opacity: 1; } }
</style>
