<!-- Settings group: bold heading over a hairline (a fieldset, so it is announced as a group). -->
<script lang="ts">
  import type { Snippet } from "svelte";
  let { legend, children, disabled = false, id = undefined }: { legend: string; children: Snippet; disabled?: boolean; id?: string } = $props();
</script>

<fieldset class="set-group" class:disabled {id}>
  <legend>{legend}</legend>
  {@render children()}
</fieldset>
