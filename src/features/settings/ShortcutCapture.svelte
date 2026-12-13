<!--
  Key-capture field: focus it (or press "Change") and press a key combination.
  Esc cancels; the captured accelerator is passed to oncapture.
-->
<script lang="ts">
  import { formatAccelerator } from "./shortcut";
  let { value, label, oncapture, disabled = false }:
    { value: string | null; label: string; oncapture: (acc: string) => void; disabled?: boolean } = $props();

  let recording = $state(false);
  let hint = $state<string | null>(null);
  let el: HTMLButtonElement;

  export function start() { recording = true; hint = null; el?.focus(); }

  function onkeydown(e: KeyboardEvent) {
    if (!recording) {
      if (e.key === "Enter" || e.key === " ") { e.preventDefault(); start(); }
      return;
    }
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape" && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) { recording = false; hint = null; return; }
    const acc = formatAccelerator(e);
    if (!acc) {
      const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean);
      hint = mods.length ? `${mods.join("+")}+…` : "Include Ctrl, Alt or Super";
      return;
    }
    recording = false;
    hint = null;
    oncapture(acc);
  }
</script>

<button
  type="button" class="key-capture" class:recording bind:this={el} {disabled}
  aria-label={`${label} shortcut: ${value ?? "disabled"}. ${recording ? "Press the new combination, or Escape to cancel." : "Press Enter to change."}`}
  onclick={() => (recording ? null : start())} {onkeydown} onblur={() => { recording = false; hint = null; }}
>
  {#if recording}<span class="kc-rec">{hint ?? "Press keys…"}</span>
  {:else if value}{#each value.split("+") as k, i (i)}{#if i > 0}<span class="kc-plus">+</span>{/if}<kbd>{k}</kbd>{/each}
  {:else}<span class="muted">Disabled</span>{/if}
</button>
