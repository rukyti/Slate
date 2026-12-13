<!--
  Backup list with confirmed restore, plus "Restore from file…". Shared by the Data
  settings section and the database recovery screen.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../../services/api";
  import type { BackupInfo } from "../../types";
  import { formatDateTime } from "../../utils/format";
  import ConfirmDialog from "../../components/master/ConfirmDialog.svelte";

  let { onrestored = undefined, refreshKey = 0 }: { onrestored?: (b: BackupInfo) => void; refreshKey?: number } = $props();

  let backups = $state<BackupInfo[] | null>(null);
  let error = $state<string | null>(null);
  let confirm = $state<{ kind: "listed"; backup: BackupInfo } | { kind: "file" } | null>(null);
  let done = $state<string | null>(null);

  export async function reload() {
    try { backups = await api.listBackups(); error = null; }
    catch (e) { error = e instanceof Error ? e.message : String(e); backups = backups ?? []; }
  }

  onMount(() => { void reload(); });
  let lastKey = 0;
  $effect(() => { if (refreshKey !== lastKey) { lastKey = refreshKey; void reload(); } });

  const KIND: Record<BackupInfo["kind"], string> = { auto: "Automatic", manual: "Manual", safety: "Safety" };

  function size(b: number) {
    return b < 1024 ? `${b} B` : b < 1024 * 1024 ? `${(b / 1024).toFixed(0)} KB` : `${(b / 1024 / 1024).toFixed(1)} MB`;
  }

  async function doRestore() {
    if (!confirm) return;
    const c = confirm;
    const r = c.kind === "listed" ? await api.restoreBackup(c.backup.fileName) : await api.restoreBackupFromFile();
    confirm = null;
    if (r) {
      done = `Restored the backup from ${formatDateTime(r.createdUtc)}. Your previous data was saved as a safety backup first.`;
      await reload();
      onrestored?.(r);
    }
  }
</script>

{#if done}<p class="banner banner-ok" role="status">{done}</p>{/if}
{#if error}<p class="field-error" role="alert">{error}</p>{/if}

<div class="table-wrap backups">
  <table class="data-table compact">
    <thead><tr><th scope="col">Created</th><th scope="col">Type</th><th scope="col" class="num">Size</th><th scope="col"><span class="sr-only">Actions</span></th></tr></thead>
    <tbody>
      {#if backups === null}
        <tr class="empty-row"><td colspan="4">Loading…</td></tr>
      {:else}
        {#each backups as b (b.fileName)}
          <tr>
            <td title={b.fileName}>{formatDateTime(b.createdUtc)}</td>
            <td>{KIND[b.kind]}</td>
            <td class="num">{size(b.sizeBytes)}</td>
            <td class="row-actions"><button type="button" class="btn btn-sm" onclick={() => (confirm = { kind: "listed", backup: b })}>Restore…</button></td>
          </tr>
        {:else}
          <tr class="empty-row"><td colspan="4">No backups yet.</td></tr>
        {/each}
      {/if}
    </tbody>
  </table>
</div>
<button type="button" class="btn btn-sm" onclick={() => (confirm = { kind: "file" })}>Restore from file…</button>

{#if confirm}
  {@const c = confirm}
  <ConfirmDialog
    title={c.kind === "listed" ? "Restore this backup?" : "Restore from a file?"}
    message={c.kind === "listed"
      ? `Slate will replace your current data with the backup from ${formatDateTime(c.backup.createdUtc)}. A safety backup of your current data is created first, so this can be undone by restoring that safety backup.`
      : "You’ll choose a Slate backup file next. Slate checks the file, creates a safety backup of your current data first, then replaces your current data with the file’s contents."}
    confirmLabel={c.kind === "listed" ? "Restore backup" : "Choose file…"}
    oncancel={() => (confirm = null)}
    onconfirm={doRestore}
  />
{/if}
