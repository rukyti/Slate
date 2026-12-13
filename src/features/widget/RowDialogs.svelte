<!-- Small in-widget prompts: custom delay, skip reason, permanent delete confirmation. -->
<script lang="ts" module>
  import type { Occurrence } from "../../types";</script>

<script lang="ts">
  import SheetDialog from "../../components/SheetDialog.svelte";
  import { toDateString } from "../../utils/format";

  export type RowDialog = { kind: "delay" | "skip" | "delete"; occ: Occurrence };

  let { dialog, onclose, ondelay, onskip, ondelete }: {
    dialog: RowDialog;
    onclose: () => void;
    ondelay: (o: Occurrence, untilUtc: string, note: string | null) => Promise<void>;
    onskip: (o: Occurrence, reason: string | null) => Promise<void>;
    ondelete: (o: Occurrence) => Promise<void>;
  } = $props();

  function tomorrow() { const d = new Date(); d.setDate(d.getDate() + 1); return toDateString(d); }

  let date = $state(tomorrow());
  let time = $state("09:00");
  let text = $state("");
  let error = $state<string | null>(null);
  let busy = $state(false);

  async function run(fn: () => Promise<void>) {
    if (busy) return;
    busy = true;
    error = null;
    try { await fn(); onclose(); }
    catch (e) { error = e instanceof Error ? e.message : String(e); }
    finally { busy = false; }
  }

  function submitDelay(e: SubmitEvent) {
    e.preventDefault();
    const when = new Date(`${date}T${time || "00:00"}`);
    if (!date || Number.isNaN(when.getTime())) { error = "Choose a date and time."; return; }
    if (when.getTime() <= Date.now()) { error = "Choose a time in the future."; return; }
    void run(() => ondelay(dialog.occ, when.toISOString(), text.trim() || null));
  }
  function submitSkip(e: SubmitEvent) {
    e.preventDefault();
    void run(() => onskip(dialog.occ, text.trim() || null));
  }
  function submitDelete(e: SubmitEvent) {
    e.preventDefault();
    void run(() => ondelete(dialog.occ));
  }
</script>

{#if dialog.kind === "delay"}
  <SheetDialog title="Delay until" {onclose}>
    <form class="dlg" onsubmit={submitDelay}>
      <p class="dlg-task" title={dialog.occ.title}>{dialog.occ.title}</p>
      <div class="dlg-row">
        <input class="dlg-input" type="date" aria-label="Date" bind:value={date} min={toDateString(new Date())} data-autofocus />
        <input class="dlg-input" type="time" aria-label="Time" bind:value={time} />
      </div>
      <input class="dlg-input" aria-label="Note (optional)" placeholder="Note (optional)" maxlength="200" bind:value={text} />
      {#if error}<p class="dlg-error" role="alert">{error}</p>{/if}
      <div class="dlg-actions">
        <button type="button" class="dlg-btn quiet" onclick={onclose}>Cancel</button>
        <button type="submit" class="dlg-btn primary" disabled={busy}>Delay</button>
      </div>
    </form>
  </SheetDialog>
{:else if dialog.kind === "skip"}
  <SheetDialog title="Skip this time" {onclose}>
    <form class="dlg" onsubmit={submitSkip}>
      <p class="dlg-task" title={dialog.occ.title}>{dialog.occ.title}</p>
      <input class="dlg-input" aria-label="Reason (optional)" placeholder="Reason (optional)" maxlength="200" bind:value={text} data-autofocus />
      {#if error}<p class="dlg-error" role="alert">{error}</p>{/if}
      <div class="dlg-actions">
        <button type="button" class="dlg-btn quiet" onclick={onclose}>Cancel</button>
        <button type="submit" class="dlg-btn primary" disabled={busy}>Skip</button>
      </div>
    </form>
  </SheetDialog>
{:else}
  <SheetDialog title="Delete task permanently?" role="alertdialog" {onclose}>
    <form class="dlg" onsubmit={submitDelete}>
      <p class="dlg-text">
        “<span class="dlg-strong">{dialog.occ.title}</span>” and all of its history will be removed. This can't be undone.
        Archive it instead to keep its history.
      </p>
      {#if error}<p class="dlg-error" role="alert">{error}</p>{/if}
      <div class="dlg-actions">
        <button type="button" class="dlg-btn quiet" onclick={onclose} data-autofocus>Cancel</button>
        <button type="submit" class="dlg-btn danger" disabled={busy}>Delete</button>
      </div>
    </form>
  </SheetDialog>
{/if}

<style>
  .dlg { display: flex; flex-direction: column; gap: 8px; }
  .dlg-task { margin: 0; color: var(--fg-muted); font-size: 0.9em; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .dlg-text { margin: 0; font-size: 0.9em; color: var(--fg-muted); overflow-wrap: anywhere; }
  .dlg-strong { color: var(--fg); font-weight: 600; }
  .dlg-row { display: flex; gap: 6px; flex-wrap: wrap; }
  .dlg-row .dlg-input { flex: 1; min-width: 7em; }
  .dlg-input {
    border: 1px solid var(--border); background: var(--bg-input); color: var(--fg);
    border-radius: 5px; padding: 3px 7px; font-size: 0.93em; outline: none; min-width: 0;
  }
  .dlg-input:focus { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); }
  .dlg-error { margin: 0; font-size: 0.82em; color: var(--danger); }
  .dlg-actions { display: flex; justify-content: flex-end; gap: 6px; }
  .dlg-btn {
    border: 1px solid var(--border); background: var(--bg-input); color: var(--fg);
    border-radius: 5px; padding: 2px 12px; font-size: 0.9em; line-height: 1.5;
  }
  .dlg-btn.quiet { background: transparent; border-color: transparent; color: var(--fg-muted); }
  .dlg-btn.quiet:hover { color: var(--fg); background: color-mix(in srgb, var(--fg) 7%, transparent); }
  .dlg-btn.primary { background: var(--accent); border-color: var(--accent); color: var(--accent-fg); }
  .dlg-btn.danger { background: var(--danger); border-color: var(--danger); color: var(--ink-inv, #fff); }
  .dlg-btn:disabled { opacity: 0.6; }
</style>
