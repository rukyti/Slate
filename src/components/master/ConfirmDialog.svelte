<!-- Confirmation for permanent or data-replacing actions. Shows API errors inline. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import Dialog from "./Dialog.svelte";

  let {
    title,
    message = undefined,
    details = undefined,
    confirmLabel = "Confirm",
    danger = false,
    onconfirm,
    oncancel,
  }: {
    title: string;
    message?: string;
    details?: Snippet;
    confirmLabel?: string;
    danger?: boolean;
    onconfirm: () => Promise<void> | void;
    oncancel: () => void;
  } = $props();

  let busy = $state(false);
  let error = $state<string | null>(null);

  async function confirm() {
    busy = true;
    error = null;
    try {
      await onconfirm();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog {title} onclose={oncancel} role="alertdialog" width={420}>
  {#if message}<p class="dlg-msg">{message}</p>{/if}
  {#if details}{@render details()}{/if}
  {#if error}<p class="field-error" role="alert">{error}</p>{/if}
  {#snippet footer()}
    <button type="button" class="btn" onclick={oncancel} disabled={busy}>Cancel</button>
    <button type="button" class="btn" class:btn-danger={danger} class:btn-primary={!danger} onclick={confirm} disabled={busy} data-autofocus>{confirmLabel}</button>
  {/snippet}
</Dialog>
