<!-- One labelled setting: label + help text on the left, control on the right, inline error below. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  let { label, help = undefined, error = undefined, forId = undefined, children, extra = undefined, stack = false }:
    { label: string; help?: string; error?: string; forId?: string; children: Snippet; extra?: Snippet; stack?: boolean } = $props();
  const helpId = `help-${Math.random().toString(36).slice(2, 9)}`;
</script>

<div class="set-row" class:has-error={!!error} class:stack>
  <div class="set-text">
    {#if forId}<label for={forId} class="set-label">{label}</label>{:else}<span class="set-label">{label}</span>{/if}
    {#if help}<p class="set-help" id={helpId}>{help}</p>{/if}
    {#if extra}{@render extra()}{/if}
  </div>
  <div class="set-control">{@render children()}</div>
  {#if error}<p class="field-error set-error" role="alert">{error}</p>{/if}
</div>
