<!--
  Notes library (simpler pass): title, count caption, "New note", a search field and the
  Active / Archive tab. Each row: colour chip, title, a two-line plain-text preview, "On
  desktop" when its window is open and the updated time in pixel type, plus row actions.
  Clicking a row opens the note on the desktop. Refreshes on `slate://changed` "notes".
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { api, onChange } from "../../services/api";
  import type { Note } from "../../types";
  import ConfirmDialog from "../../components/master/ConfirmDialog.svelte";
  import PixelIcon from "../dashboard/PixelIcon.svelte";
  import { nav, type NotesTab } from "../dashboard/nav.svelte";
  import { NOTE_COLOR_LABEL, NOTE_SWATCH, noteTitle, notePreview, notesQuery, noteUpdated } from "./notes";

  const TABS: { id: NotesTab; label: string }[] = [{ id: "active", label: "Active" }, { id: "archive", label: "Archive" }];

  let text = $state("");
  let applied = $state("");
  let notes = $state<Note[]>([]);
  let loading = $state(true);
  let loaded = $state(false);
  let error = $state<string | null>(null);
  let actionError = $state<string | null>(null);
  let toDelete = $state<Note | null>(null);
  let token = 0;
  let debounce: ReturnType<typeof setTimeout> | undefined;

  let archived = $derived(nav.notesTab === "archive");

  async function load() {
    const my = ++token;
    loading = true;
    try {
      const r = await api.listNotes(notesQuery(applied, archived));
      if (my !== token) return;
      notes = r;
      error = null;
      loaded = true;
    } catch (e) {
      if (my === token) error = e instanceof Error ? e.message : String(e);
    } finally {
      if (my === token) loading = false;
    }
  }

  $effect(() => { void applied; void archived; void load(); });

  onMount(() => {
    const un = onChange((e) => { if (e.scopes.some((s) => s === "notes" || s === "data")) void load(); });
    return () => { clearTimeout(debounce); void un.then((f) => f()); };
  });

  function onText(v: string) {
    text = v;
    clearTimeout(debounce);
    debounce = setTimeout(() => (applied = v), 200);
  }

  async function act(fn: () => Promise<unknown>, reload = true) {
    actionError = null;
    try {
      await fn();
      if (reload) await load();
    } catch (e) {
      actionError = e instanceof Error ? e.message : String(e);
    }
  }

  const openNote = (n: Note) => act(() => api.openNote(n.id));
  const archiveNote = (n: Note) => act(() => api.archiveNote(n.id));
  const restoreNote = (n: Note) => act(() => api.restoreNote(n.id));

  async function newNote() {
    await act(() => api.createNote(null, true), false);
    if (!actionError) {
      if (nav.notesTab !== "active") nav.notesTab = "active";
      else await load();
    }
  }

  function onRowClick(n: Note) {
    if (!archived) void openNote(n);
  }

  function onTabKey(e: KeyboardEvent) {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
    e.preventDefault();
    nav.notesTab = nav.notesTab === "active" ? "archive" : "active";
    queueMicrotask(() => document.getElementById(`notes-tab-${nav.notesTab}`)?.focus());
  }

  let caption = $derived.by(() => {
    const n = notes.length;
    const noun = n === 1 ? "note" : "notes";
    if (applied.trim()) return { n, rest: `${noun} matching “${applied.trim()}”` };
    return { n, rest: archived ? `archived ${noun}` : `${noun}${notes.some((x) => x.open) ? ` · ${notes.filter((x) => x.open).length} on desktop` : ""}` };
  });

  let emptyText = $derived(
    applied.trim() ? "No notes match your search."
      : archived ? "No archived notes. Archived notes are kept here until you delete them."
      : "No notes yet. Use “New note” to put one on the desktop.",
  );
</script>

<section class="view view-notes" aria-labelledby="notes-title">
  <header class="view-head">
    <div class="view-titles">
      <h1 id="notes-title">Notes</h1>
      {#if loaded}<p class="view-sub nl-caption"><span class="lcd-dot">{caption.n}</span> {caption.rest}</p>{/if}
    </div>
    <button type="button" class="btn btn-primary nl-new" onclick={newNote}><PixelIcon name="plus" />New note</button>
  </header>

  <div class="toolbar nl-toolbar">
    <label class="search-field small">
      <PixelIcon name="search" />
      <span class="sr-only">Search notes</span>
      <input type="search" placeholder="Search notes" value={text} oninput={(e) => onText(e.currentTarget.value)} />
    </label>
    <span class="toolbar-space"></span>
    <div class="keygroup" role="tablist" aria-label="Notes" tabindex="-1" onkeydown={onTabKey}>
      {#each TABS as t (t.id)}
        <button type="button" role="tab" id={`notes-tab-${t.id}`} aria-selected={nav.notesTab === t.id} aria-controls="notes-panel"
          tabindex={nav.notesTab === t.id ? 0 : -1} onclick={() => (nav.notesTab = t.id)}>{t.label}</button>
      {/each}
    </div>
  </div>

  {#if actionError}<p class="banner banner-error" role="alert">{actionError}</p>{/if}
  {#if error}<p class="banner banner-error" role="alert">Couldn’t load notes: {error}</p>{/if}

  <div id="notes-panel" role="tabpanel" aria-labelledby={`notes-tab-${nav.notesTab}`} aria-busy={loading}>
    <ul class="nl-rows" aria-label={archived ? "Archived notes" : "Notes"}>
      {#each notes as n (n.id)}
        {@const title = noteTitle(n)}
        {@const preview = notePreview(n)}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
        <li class="nl-row" class:archived onclick={() => onRowClick(n)} data-note-id={n.id}>
          <span class="nl-chip" style:background={NOTE_SWATCH[n.color]} title={NOTE_COLOR_LABEL[n.color]} role="img" aria-label="{NOTE_COLOR_LABEL[n.color]} note"></span>
          <span class="nl-main">
            {#if archived}
              <span class="nl-title" class:untitled={!n.title.trim()}>{title}</span>
            {:else}
              <button type="button" class="cell-link nl-title" class:untitled={!n.title.trim()} title="Open on desktop"
                onclick={(e) => { e.stopPropagation(); void openNote(n); }}>{title}</button>
            {/if}
            {#if preview}<span class="nl-preview">{preview}</span>{/if}
          </span>
          {#if n.open && !archived}<span class="nl-state">On desktop</span>{/if}
          <span class="nl-time lcd-dot" title={`Updated ${new Date(n.updatedAt).toLocaleString()}`}>{noteUpdated(n.updatedAt)}</span>
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <span class="nl-actions" onclick={(e) => e.stopPropagation()}>
            {#if archived}
              <button type="button" class="text-btn" aria-label={`Restore ${title}`} onclick={() => restoreNote(n)}>Restore</button>
              <button type="button" class="text-btn nl-danger" aria-label={`Delete ${title} forever`} onclick={() => (toDelete = n)}>Delete forever</button>
            {:else}
              <button type="button" class="text-btn" aria-label={`Open ${title} on desktop`} onclick={() => openNote(n)}>Open on desktop</button>
              <button type="button" class="text-btn" aria-label={`Archive ${title}`} onclick={() => archiveNote(n)}>Archive</button>
              <button type="button" class="text-btn nl-danger" aria-label={`Delete ${title}`} onclick={() => (toDelete = n)}>Delete</button>
            {/if}
          </span>
        </li>
      {:else}
        <li class="nl-empty">{loading && !loaded ? "Loading…" : emptyText}</li>
      {/each}
    </ul>
  </div>
</section>

{#if toDelete}
  {@const n = toDelete}
  <ConfirmDialog
    title="Delete note forever?"
    message={`“${noteTitle(n)}” will be deleted permanently. This cannot be undone.`}
    confirmLabel="Delete forever" danger
    oncancel={() => (toDelete = null)}
    onconfirm={async () => { await api.deleteNote(n.id); toDelete = null; await load(); }}
  />
{/if}
