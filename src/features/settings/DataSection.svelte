<script lang="ts">
  import { api } from "../../services/api";
  import type { ImportReport, Settings } from "../../types";
  import type { Saver } from "./saver.svelte";
  import SettingRow from "./SettingRow.svelte";
  import ToggleRow from "./ToggleRow.svelte";
  import BackupRestore from "./BackupRestore.svelte";
  import SettingGroup from "./SettingGroup.svelte";

  let { s, saver }: { s: Settings; saver: Saver } = $props();
  const d = $derived(s.data);

  let msg = $state<string | null>(null);
  let err = $state<string | null>(null);
  let report = $state<ImportReport | null>(null);
  let busy = $state(false);
  let refreshKey = $state(0);

  async function run(fn: () => Promise<string | null>) {
    msg = err = null;
    busy = true;
    try { msg = await fn(); } catch (e) { err = e instanceof Error ? e.message : String(e); } finally { busy = false; }
  }

  const backupNow = () => run(async () => { await api.backupNow(); refreshKey++; return "Backup created."; });
  const exportJson = () => run(async () => { const r = await api.exportJson(); return r ? `Exported ${r.rows} records to ${r.path}` : null; });
  const exportCsv = () => run(async () => { const r = await api.exportCsv(); return r ? `Exported ${r.rows} rows to ${r.path}` : null; });
  const importJson = () => run(async () => { report = null; const r = await api.importJson(); report = r; return r ? "Import finished." : null; });
</script>

<div class="settings-cols">
  <div class="settings-col">
    <SettingGroup legend="Data & backup" id="set-data">
      <ToggleRow label="Automatic backups" help="Once per productivity day when something changed. Stored locally next to your data." checked={d.autoBackup} error={saver.errors.autoBackup}
        onchange={(v) => saver.save("autoBackup", (x) => { x.data.autoBackup = v; })} />
      <SettingRow label="Keep automatic backups" forId="set-retention" help="Number of daily backups to keep (1–90). Manual and safety backups are not removed automatically." error={saver.errors.backupRetention}>
        <input id="set-retention" type="number" min="1" max="90" class="num-input" value={d.backupRetention} disabled={!d.autoBackup}
          onchange={(e) => { const v = Math.round(Number(e.currentTarget.value)); void saver.save("backupRetention", (x) => { x.data.backupRetention = v; }); }} />
      </SettingRow>
      <div class="set-actions">
        <button type="button" class="btn btn-sm" disabled={busy} onclick={backupNow}>Create backup now</button>
        <button type="button" class="text-btn" onclick={() => run(async () => { await api.openBackupDir(); return null; })}>Open backup folder</button>
      </div>
      <h3 class="set-subhead">Restore</h3>
      <BackupRestore {refreshKey} />
    </SettingGroup>
  </div>
  <div class="settings-col">
    <SettingGroup legend="Export & import">
      <div class="set-actions" role="group" aria-label="Data actions">
        <button type="button" class="btn btn-sm" disabled={busy} onclick={exportJson}>Export JSON…</button>
        <button type="button" class="btn btn-sm" disabled={busy} onclick={exportCsv}>Export CSV…</button>
        <button type="button" class="btn btn-sm" disabled={busy} onclick={importJson}>Import JSON…</button>
        <button type="button" class="text-btn" onclick={() => run(async () => { await api.openDataDir(); return null; })}>Open data folder</button>
      </div>
      {#if msg}<p class="set-ok" role="status">{msg}</p>{/if}
      {#if err}<p class="field-error" role="alert">{err}</p>{/if}
      {#if report}
        <div class="import-report" role="status">
          <p>Added {report.tasksAdded} tasks, {report.occurrencesAdded} occurrences, {report.eventsAdded} history events and {report.categoriesAdded} categories.
            {#if report.tasksSkipped}{report.tasksSkipped} tasks were already present and skipped.{/if}</p>
          {#if report.warnings.length}
            <ul class="warn-list">{#each report.warnings as w, i (i)}<li>{w}</li>{/each}</ul>
          {/if}
        </div>
      {/if}
      <p class="set-help">Exports are plain files you can keep or open elsewhere. Importing adds records from a Slate JSON export; nothing is overwritten.</p>
    </SettingGroup>
  </div>
</div>
