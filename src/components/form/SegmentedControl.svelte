<!--
  Compact segmented control (radio group). Arrow keys move the selection, as with native radios.
  Styled with inherited theme variables so it works on the sticky note and in neutral windows.
-->
<script lang="ts" generics="T extends string">
  let {
    options,
    value,
    onchange,
    label,
    disabled = false,
    size = "md",
  }: {
    options: { value: T; label: string; title?: string }[];
    value: T;
    onchange: (v: T) => void;
    label: string;
    disabled?: boolean;
    size?: "sm" | "md";
  } = $props();

  let root: HTMLDivElement;

  function onkeydown(e: KeyboardEvent) {
    const dir = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!dir || disabled) return;
    e.preventDefault();
    const i = options.findIndex((o) => o.value === value);
    const next = options[(i + dir + options.length) % options.length];
    onchange(next.value);
    queueMicrotask(() => root.querySelector<HTMLButtonElement>('[aria-checked="true"]')?.focus());
  }
</script>

<div class="seg seg-{size}" role="radiogroup" tabindex="-1" aria-label={label} bind:this={root} {onkeydown}>
  {#each options as o (o.value)}
    <button
      type="button"
      role="radio"
      aria-checked={o.value === value}
      tabindex={o.value === value ? 0 : -1}
      title={o.title}
      {disabled}
      onclick={() => onchange(o.value)}
    >{o.label}</button>
  {/each}
</div>

<style>
  .seg {
    display: inline-flex;
    padding: 2px;
    gap: 2px;
    border-radius: 6px;
    background: var(--seg-bg, color-mix(in srgb, var(--fg, #222) 7%, transparent));
    flex-wrap: wrap;
    max-width: 100%;
  }
  button {
    border: 0;
    background: transparent;
    color: var(--fg-muted, #555);
    padding: 3px 9px;
    border-radius: 4px;
    font-size: 0.86em;
    line-height: 1.35;
    white-space: nowrap;
    transition: background-color var(--dur, 120ms) var(--ease, ease), color var(--dur, 120ms) var(--ease, ease);
  }
  .seg-sm button { padding: 2px 6px; font-size: 0.82em; }
  button:hover:not(:disabled) { color: var(--fg, #222); }
  button[aria-checked="true"] {
    background: var(--seg-active, var(--bg-input, #fff));
    color: var(--fg, #222);
    box-shadow: 0 0 0 1px var(--border, rgba(0, 0, 0, 0.12));
  }
  button:disabled { opacity: 0.55; }
</style>
