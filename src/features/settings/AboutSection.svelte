<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../../services/api";
  import type { AppInfo } from "../../types";
  import licences from "../../../docs/THIRD_PARTY_LICENSES.md?raw";

  let info = $state<AppInfo | null>(null);
  let showLicences = $state(false);
  onMount(() => { api.appInfo().then((i) => (info = i)).catch(() => {}); });
</script>

<div class="about">
  <p class="about-name">Slate {#if info}<span class="muted">{info.version}</span>{/if}</p>
  {#if info}
    <dl class="kv">
      <dt>Build</dt><dd>{info.buildProfile} · {info.target}</dd>
      <dt>Database</dt><dd class="path">{info.dbPath} <span class="muted">(schema v{info.schemaVersion})</span></dd>
      <dt>Data folder</dt><dd class="path">{info.dataDir}</dd>
      <dt>Backups</dt><dd class="path">{info.backupDir}</dd>
    </dl>
  {/if}

  <h3 class="set-subhead">Privacy</h3>
  <p>Slate works fully offline. It has no account, no telemetry or analytics, and makes no network requests. Your tasks are stored only on this computer in a local SQLite database, which is not encrypted; anyone with access to your user account can read it. Data leaves this computer only when you export it.</p>

  <h3 class="set-subhead">Open-source licences</h3>
  <button type="button" class="btn btn-sm" aria-expanded={showLicences} aria-controls="licences" onclick={() => (showLicences = !showLicences)}>
    {showLicences ? "Hide licences" : "Show licences"}
  </button>
  {#if showLicences}<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<pre id="licences" class="licences" tabindex="0" aria-label="Open-source licences">{licences}</pre>{/if}
</div>
