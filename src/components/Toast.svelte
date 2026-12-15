<!-- Renders the single toast from toast.svelte.ts. Hover/focus pauses expiry. -->
<script lang="ts">
  import { toast } from "./toasts.svelte";

  const t = $derived(toast.current);
</script>

<div class="toast-region" aria-live="polite">
  {#if t}
    {#key t.id}
      <div
        class="toast" class:toast-error={t.kind === "error"} role={t.kind === "error" ? "alert" : "status"}
        onpointerenter={() => toast.pause()} onpointerleave={() => toast.resume()}
        onfocusin={() => toast.pause()} onfocusout={() => toast.resume()}
      >
        <span class="toast-msg">{t.message}</span>
        {#if t.undo}
          <span class="toast-dot" aria-hidden="true">·</span>
          <button type="button" class="toast-undo" onclick={() => toast.runUndo()}>Undo</button>
        {/if}
      </div>
    {/key}
  {/if}
</div>

<style>
  .toast-region {
    position: absolute;
    left: 0; right: 0; bottom: var(--toast-bottom, 10px);
    display: flex; justify-content: center;
    pointer-events: none;
    z-index: 60;
  }
  .toast {
    pointer-events: auto;
    display: inline-flex; align-items: center; gap: 6px;
    max-width: calc(100% - 20px);
    padding: 5px 6px 5px 12px;
    border-radius: 6px;
    background: var(--toast-bg, #2b2b2b);
    color: var(--toast-fg, #f4f4f4);
    font-size: 0.88em;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.18);
    animation: toast-in var(--dur, 120ms) var(--ease, ease);
  }
  .toast-error { padding-right: 12px; }
  .toast-msg { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .toast-dot { opacity: 0.5; }
  .toast-undo {
    border: 0; background: transparent; color: var(--toast-accent, #f1d77a);
    font-weight: 600; padding: 1px 6px; border-radius: 4px;
  }
  .toast-undo:hover { background: rgba(255, 255, 255, 0.1); }
  @keyframes toast-in { from { opacity: 0; transform: translateY(4px); } to { opacity: 1; transform: none; } }
</style>
