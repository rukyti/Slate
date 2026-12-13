<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../../services/api";
  import type { PlatformInfo, Settings, ShortcutAction, ShortcutSettings, ShortcutStatus } from "../../types";
  import type { Saver } from "./saver.svelte";
  import ShortcutCapture from "./ShortcutCapture.svelte";
  import { DEFAULT_SHORTCUTS, SHORTCUT_ROWS } from "./shortcut";

  let { s, saver }: { s: Settings; saver: Saver } = $props();
  let statuses = $state<ShortcutStatus[]>([]);
  let platform = $state<PlatformInfo | null>(null);
  let rowErrors = $state<Partial<Record<ShortcutAction, string>>>({});
  let busy = $state<ShortcutAction | null>(null);

  async function refresh() { try { statuses = await api.shortcutStatus(); } catch { /* keep last */ } }
  onMount(() => {
    void refresh();
    api.platformInfo().then((p) => (platform = p)).catch(() => {});
  });

  function statusOf(a: ShortcutAction) { return statuses.find((x) => x.action === a); }

  async function set(action: ShortcutAction, key: keyof ShortcutSettings, acc: string | null) {
    rowErrors[action] = undefined;
    busy = action;
    try {
      if (acc) {
        const test = await api.testShortcut(action, acc);
        if (!test.registered) {
          rowErrors[action] = test.error ?? `${acc} could not be registered. Try another combination.`;
          return;
        }
      }
      const ok = await saver.save(`shortcut-${action}`, (x) => { x.shortcuts[key] = acc; });
      if (!ok) rowErrors[action] = saver.errors[`shortcut-${action}`];
    } catch (e) {
      rowErrors[action] = e instanceof Error ? e.message : String(e);
    } finally {
      busy = null;
      await refresh();
    }
  }

  async function restoreDefaults() {
    rowErrors = {};
    await saver.save("shortcuts", (x) => { x.shortcuts = { ...DEFAULT_SHORTCUTS }; });
    await refresh();
  }
</script>

{#if platform && !platform.globalShortcutsSupported}
  <p class="banner banner-info" role="status">
    Global shortcuts aren’t available in this session{platform.sessionType === "wayland" ? " (Wayland does not let apps register system-wide keys)" : ""}.
    The message next to each shortcut suggests an alternative, such as your desktop’s own keyboard shortcut settings.
  </p>
{/if}

<div class="shortcut-table" role="table" aria-label="Global shortcuts">
  {#each SHORTCUT_ROWS as r (r.action)}
    {@const st = statusOf(r.action)}
    {@const err = rowErrors[r.action] ?? st?.error ?? null}
    <div class="sc-row" role="row">
      <div class="sc-label" role="rowheader" title={r.description}>
        <span class="set-label">{r.label}</span>
        {#if err}<span class="field-error">{err}</span>
        {:else if s.shortcuts[r.key] && st && !st.registered}<span class="sc-note">Not registered</span>{/if}
      </div>
      <div class="sc-control" role="cell" aria-live="polite">
        <button type="button" class="text-btn sc-disable" disabled={!s.shortcuts[r.key] || busy === r.action} onclick={() => set(r.action, r.key, null)}>Disable</button>
        <ShortcutCapture value={s.shortcuts[r.key]} label={r.label} disabled={busy === r.action} oncapture={(acc) => set(r.action, r.key, acc)} />
      </div>
    </div>
  {/each}
</div>
<div class="sc-foot">
  <p class="set-help">Click a shortcut, then press the new keys. Slate checks that it is free before saving.</p>
  <button type="button" class="text-btn" onclick={restoreDefaults}>Restore defaults</button>
</div>
{#if saver.errors.shortcuts}<p class="field-error" role="alert">{saver.errors.shortcuts}</p>{/if}
