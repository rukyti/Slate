<!-- Archived task definitions: restore (reversible) or delete permanently (confirmed). -->
<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { api, onChange } from "../../services/api";
  import type { Task } from "../../types";
  import LineIcon from "../../components/LineIcon.svelte";
  import ConfirmDialog from "../../components/master/ConfirmDialog.svelte";
  import { formatDate } from "../../utils/format";
  import { scheduleSummary } from "./labels";
  import { nav } from "../dashboard/nav.svelte";

  /** Optional view switcher (Active / Archive keys) rendered in the header. */
  let { tabs = undefined }: { tabs?: Snippet } = $props();

  let tasks = $state<Task[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let toDelete = $state<Task | null>(null);

  async function load() {
    loading = true;
    try {
      tasks = await api.listTasks({ text: null, section: null, categoryId: null, archived: true, sort: "alphabetical", descending: false });
      error = null;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void load();
    const un = onChange((e) => { if (e.scopes.some((s) => s === "tasks" || s === "data")) void load(); });
    return () => { void un.then((f) => f()); };
  });

  async function restore(t: Task) {
    try { await api.restoreTask(t.id); await load(); } catch (e) { error = e instanceof Error ? e.message : String(e); }
  }
</script>

<section class="view view-archive" aria-labelledby="arch-title">
  <header class="view-head">
    <div class="view-titles">
      <h1 id="arch-title">Archive</h1>
      <p class="muted view-sub">Archived tasks are no longer scheduled. Their history is kept and still counts in past statistics.</p>
    </div>
    {#if tabs}{@render tabs()}{/if}
  </header>
  {#if error}<p class="banner banner-error" role="alert">{error}</p>{/if}
  <div class="table-wrap" aria-busy={loading}>
    <table class="data-table">
      <thead><tr><th scope="col" class="col-title">Task</th><th scope="col">Schedule</th><th scope="col">Archived</th><th scope="col"><span class="sr-only">Actions</span></th></tr></thead>
      <tbody>
        {#each tasks as t (t.id)}
          <tr>
            <td class="col-title"><button type="button" class="cell-link" onclick={() => nav.openTask(t.id)}>{t.title}</button></td>
            <td>{scheduleSummary(t.schedule)}</td>
            <td>{t.archivedUtc ? formatDate(t.archivedUtc, { year: true }) : "—"}</td>
            <td class="row-actions">
              <button type="button" class="btn btn-sm" onclick={() => restore(t)}><LineIcon name="undo" size={14} /> Restore</button>
              <button type="button" class="btn btn-sm btn-danger-ghost" onclick={() => (toDelete = t)}><LineIcon name="trash" size={14} /> Delete permanently</button>
            </td>
          </tr>
        {:else}
          <tr class="empty-row"><td colspan="4">{loading ? "Loading…" : "No archived tasks."}</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
</section>

{#if toDelete}
  {@const t = toDelete}
  <ConfirmDialog
    title="Delete task permanently?"
    message={`“${t.title}” and all of its history will be deleted. This cannot be undone.`}
    confirmLabel="Delete permanently" danger
    oncancel={() => (toDelete = null)}
    onconfirm={async () => { await api.deleteTask(t.id); toDelete = null; await load(); }}
  />
{/if}
