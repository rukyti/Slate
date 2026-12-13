<!-- Tasks: the active task library, with the archive one key away. -->
<script lang="ts">
  import ActiveTasks from "../history/ActiveTasks.svelte";
  import ArchiveView from "../history/ArchiveView.svelte";
  import { nav, type TasksTab } from "./nav.svelte";

  const TABS: { id: TasksTab; label: string }[] = [{ id: "active", label: "Active" }, { id: "archive", label: "Archive" }];

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
    e.preventDefault();
    nav.tasksTab = nav.tasksTab === "active" ? "archive" : "active";
    queueMicrotask(() => document.getElementById(`tasks-tab-${nav.tasksTab}`)?.focus());
  }
</script>

{#snippet tabs()}
  <div class="keygroup" role="tablist" aria-label="Tasks" tabindex="-1" {onkeydown}>
    {#each TABS as t (t.id)}
      <button type="button" role="tab" id={`tasks-tab-${t.id}`} aria-selected={nav.tasksTab === t.id} tabindex={nav.tasksTab === t.id ? 0 : -1}
        onclick={() => (nav.tasksTab = t.id)}>{t.label}</button>
    {/each}
  </div>
{/snippet}

<div role="tabpanel" aria-labelledby={`tasks-tab-${nav.tasksTab}`} class="tasks-panel">
  {#if nav.tasksTab === "archive"}<ArchiveView {tabs} />{:else}<ActiveTasks {tabs} />{/if}
</div>
