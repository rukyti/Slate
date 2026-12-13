<!--
  Segmented control acting as a radio group (e.g. Light / Dark / System). Arrow keys move
  the selection, as with native radios. Options may carry a pixel icon; with `swatches`
  each option is a colour swatch and its label is for screen readers only.
-->
<script lang="ts" generics="T extends string">
  import PixelIcon from "../dashboard/PixelIcon.svelte";
  import type { PixelIconName } from "../dashboard/pixelIcons";

  let {
    options, value, onchange, label, disabled = false, id = undefined, swatches = false,
  }: {
    options: { value: T; label: string; icon?: PixelIconName; swatch?: string; title?: string; aria?: string; cls?: string }[];
    value: T;
    onchange: (v: T) => void;
    label: string;
    disabled?: boolean;
    id?: string;
    swatches?: boolean;
  } = $props();

  let root: HTMLDivElement;
  function onkeydown(e: KeyboardEvent) {
    const dir = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!dir || disabled) return;
    e.preventDefault();
    const i = options.findIndex((o) => o.value === value);
    onchange(options[(i + dir + options.length) % options.length].value);
    queueMicrotask(() => root.querySelector<HTMLButtonElement>('[aria-checked="true"]')?.focus());
  }
</script>

<div class="keyseg" class:swatches role="radiogroup" tabindex="-1" aria-label={label} {id} bind:this={root} {onkeydown}>
  {#each options as o (o.value)}
    <button type="button" role="radio" class={o.cls} aria-checked={o.value === value} aria-label={o.aria} tabindex={o.value === value ? 0 : -1}
      title={o.title} {disabled} onclick={() => onchange(o.value)}>
      {#if o.icon}<PixelIcon name={o.icon} />{/if}{#if o.swatch}<i class={`tint-sw tint-${o.swatch}`} aria-hidden="true"></i>{/if}<span class:sr-only={swatches}>{o.label}</span>
    </button>
  {/each}
</div>
