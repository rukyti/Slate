<!--
  "Notes" group in the global search results: active notes whose text matches the search
  (debounced api.listNotes). Clicking a note opens it on the desktop. Hidden when nothing matches.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { api, onChange } from "../../services/api";
  import type { Note } from "../../types";
  import { NOTE_COLOR_LABEL, NOTE_SWATCH, noteTitle, notePreview, notesQuery, noteUpdated } from "./notes";

  let { text }: { text: string } = $props();

  let notes = $state<Note[]>([]);
  let error = $state<string | null>(null);
  let token = 0;
  let debounce: ReturnType<typeof setTimeout> | undefined;

  async function load(q: string) {
    const my = ++token;
    if (!q.trim()) { notes = []; return; }
    try {
      const r = await api.listNotes(notesQuery(q, false));
      if (my === token) { notes = r; error = null; }
    } catch (e) {
      if (my === token) { notes = []; error = e instanceof Error ? e.message : String(e); }
    }
  }

  $effect(() => {
    const q = text;
    clearTimeout(debounce);
    debounce = setTimeout(() => void load(q), 150);
  });

  onMount(() => {
    const un = onChange((e) => { if (e.scopes.some((s) => s === "notes" || s === "data")) void load(text); });
    return () => { clearTimeout(debounce); void un.then((f) => f()); };
  });

  async function open(n: Note) {
    try { await api.openNote(n.id); } catch (e) { error = e instanceof Error ? e.message : String(e); }
  }
</script>

{#if notes.length > 0 || error}
  <section class="hist-day nl-search" aria-label="Notes">
    <h2 class="hist-day-head"><span>Notes</span><span class="hist-day-done"><span class="lcd-dot">{notes.length}</span> {notes.length === 1 ? "match" : "matches"}</span></h2>
    {#if error}<p class="banner banner-error" role="alert">Couldn’t search notes: {error}</p>{/if}
    <ul class="hist-rows">
      {#each notes as n (n.id)}
        {@const preview = notePreview(n).replace(/\n/g, " · ")}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
        <li class="hist-row nl-search-row" onclick={() => open(n)}>
          <span class="nl-chip" style:background={NOTE_SWATCH[n.color]} title={NOTE_COLOR_LABEL[n.color]} role="img" aria-label="{NOTE_COLOR_LABEL[n.color]} note"></span>
          <button type="button" class="cell-link hist-title" class:untitled={!n.title.trim()} title="Open on desktop"
            onclick={(e) => { e.stopPropagation(); void open(n); }}>{noteTitle(n)}</button>
          {#if preview}<span class="hist-note">{preview}</span>{/if}
          <span class="hist-time lcd-dot">{noteUpdated(n.updatedAt)}</span>
        </li>
      {/each}
    </ul>
  </section>
{/if}
