<script lang="ts">
  import SettingRow from "./SettingRow.svelte";
  import Switch from "./Switch.svelte";
  let { label, help = undefined, checked, error = undefined, disabled = false, onchange }:
    { label: string; help?: string; checked: boolean; error?: string; disabled?: boolean; onchange: (v: boolean) => void } = $props();
  const id = `sw-${Math.random().toString(36).slice(2, 9)}`;
</script>

<SettingRow {label} {help} {error} forId={id}>
  <Switch {id} {label} {checked} {disabled} {onchange} />
</SettingRow>
