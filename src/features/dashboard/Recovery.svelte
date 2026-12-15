<!--
  Database recovery screen, shown instead of the normal UI when the database could not
  be opened. Nothing here modifies the existing database file except an explicit restore.
-->
<script lang="ts">
  import { api } from "../../services/api";
  import type { AppInfo } from "../../types";
  import LineIcon from "../../components/LineIcon.svelte";
  import BackupRestore from "../settings/BackupRestore.svelte";

  let { info, error = null }: { info: AppInfo | null; error?: { code: string; message: string } | null } = $props();
  let err = $derived(info?.dbError ?? error);
  let actionError = $state<string | null>(null);

  async function run(fn: () => Promise<void>) {
    actionError = null;
    try { await fn(); } catch (e) { actionError = e instanceof Error ? e.message : String(e); }
  }
</script>

<main class="recovery" aria-labelledby="rec-title">
  <div class="recovery-box">
    <h1 id="rec-title"><LineIcon name="alert" size={20} /> Slate couldn’t open your data</h1>
    <p>Slate found a problem with its database and has stopped before changing anything.</p>
    {#if err}
      <dl class="kv rec-error">
        <dt>Problem</dt><dd>{err.message}</dd>
        <dt>Code</dt><dd><code>{err.code}</code></dd>
        {#if info}<dt>Database</dt><dd class="path">{info.dbPath}</dd>{/if}
      </dl>
    {/if}
    <p class="rec-safe"><strong>Your existing database file has not been modified or replaced.</strong> You can restore a backup below, or close Slate and inspect or copy the file yourself.</p>

    <h2>Restore from a backup</h2>
    <p class="muted">Restoring keeps a safety copy of the current file first.</p>
    <BackupRestore onrestored={() => window.location.reload()} />

    {#if actionError}<p class="field-error" role="alert">{actionError}</p>{/if}
    <div class="rec-actions">
      <button type="button" class="btn" onclick={() => run(() => api.openDataDir())}><LineIcon name="folder" size={14} /> Open data folder</button>
      <button type="button" class="btn" onclick={() => run(() => api.exitApp())}>Exit Slate</button>
    </div>
  </div>
</main>
