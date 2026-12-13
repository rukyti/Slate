<!--
  Master window sidebar: dark "New task" key, the global search field (Ctrl+F focuses it) and
  the flat navigation, with Settings pinned to the bottom. Arrow keys move between nav items.
  Collapses to icons when the window is narrow (the search field expands while focused).
-->
<script lang="ts">
  import PixelIcon from "./PixelIcon.svelte";
  import type { PixelIconName } from "./pixelIcons";
  import { nav, type View } from "./nav.svelte";

  let { collapsed = false }: { collapsed?: boolean } = $props();

  type Item = { view: View; label: string; icon: PixelIconName };
  const MAIN: Item[] = [
    { view: "overview", label: "Overview", icon: "overview" },
    { view: "schedule", label: "Schedule", icon: "schedule" },
    { view: "tasks", label: "Tasks", icon: "tasks" },
    { view: "notes", label: "Notes", icon: "notes" },
    { view: "history", label: "History", icon: "history" },
    { view: "calendar", label: "Calendar", icon: "calendar" },
  ];

  let searchEl = $state<HTMLInputElement | null>(null);

  /** Focus and select the global search field (Ctrl+F). */
  export function focusSearch() {
    searchEl?.focus();
    searchEl?.select();
  }

  function onSearchInput(v: string) {
    nav.search = v;
    if (v.trim()) nav.view = "search";
  }

  function open(v: View) {
    if (v === "history" && nav.view !== "history") nav.historyStatus = null;
    nav.go(v);
  }

  let root: HTMLElement;
  function onkeydown(e: KeyboardEvent) {
    const items = Array.from(root.querySelectorAll<HTMLButtonElement>(".nav-item"));
    const i = items.indexOf(document.activeElement as HTMLButtonElement);
    let n = -1;
    if (e.key === "ArrowDown") n = (i + 1) % items.length;
    else if (e.key === "ArrowUp") n = (i - 1 + items.length) % items.length;
    else if (e.key === "Home") n = 0;
    else if (e.key === "End") n = items.length - 1;
    if (n < 0) return;
    e.preventDefault();
    items[n].focus();
  }
</script>

<aside class="sidebar" class:collapsed>
  <button type="button" class="new-task" onclick={() => nav.openEditor({ mode: "create" })} title="New task (Ctrl+N)">
    <PixelIcon name="plus" /><span class="nav-label">New task</span>
  </button>
  <label class="search-field global-search" title={collapsed ? "Search (Ctrl+F)" : undefined}>
    <PixelIcon name="search" />
    <span class="sr-only">Search tasks and notes</span>
    <input
      type="search" placeholder="Search" bind:this={searchEl} value={nav.search}
      oninput={(e) => onSearchInput(e.currentTarget.value)}
      onkeydown={(e) => { if (e.key === "Enter" && nav.search.trim()) nav.view = "search"; else if (e.key === "Escape" && nav.search) { e.preventDefault(); onSearchInput(""); } }}
    />
  </label>

  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <nav class="nav" aria-label="Main" bind:this={root} {onkeydown}>
    <ul>
      {#each MAIN as it (it.view)}
        <li>
          <button type="button" class="nav-item" aria-current={nav.view === it.view ? "page" : undefined} title={collapsed ? it.label : undefined}
            onclick={() => open(it.view)}>
            <PixelIcon name={it.icon} /><span class="nav-label">{it.label}</span>
          </button>
        </li>
      {/each}
    </ul>
    <ul class="sidebar-bottom">
      <li>
        <button type="button" class="nav-item" aria-current={nav.view === "settings" ? "page" : undefined} title={collapsed ? "Settings" : undefined}
          onclick={() => open("settings")}>
          <PixelIcon name="settings" /><span class="nav-label">Settings</span>
        </button>
      </li>
    </ul>
  </nav>
</aside>
