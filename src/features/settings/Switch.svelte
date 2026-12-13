<!-- Small dark rectangular switch (a button with role="switch"); fires onchange with the new value. -->
<script lang="ts">
  let { checked, label, onchange, disabled = false, id = undefined }:
    { checked: boolean; label: string; onchange: (v: boolean) => void; disabled?: boolean; id?: string } = $props();
</script>

<button type="button" role="switch" class="switch" {id} aria-label={id ? undefined : label} aria-checked={checked} {disabled}
  onclick={() => onchange(!checked)}><span class="switch-knob" aria-hidden="true"></span></button>
