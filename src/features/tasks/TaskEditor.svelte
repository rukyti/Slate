<!--
  Shared task create/edit form used by the widget, quick-add window and master window.
  Contract (do not change): mode, task, occurrence, initialSection, initialDate, compact, autofocus,
  onsaved, oncancel.
  - Enter in the title (or Enter in notes without Shift) saves; Shift+Enter adds a newline in notes.
  - Escape cancels.
  - compact = single-line quick entry with a section switch and a "More options" expander.
  - Editing a recurring task from an occurrence asks for the scope ("This occurrence only" only
    allows a title change, per TaskUpdate).
  Styling only uses inherited custom properties (--fg, --fg-muted, --bg-input, --border, --accent,
  --accent-fg, --danger) with neutral fallbacks so it fits the sticky note and the master window.
-->
<script lang="ts">
  import { tick, type Snippet } from "svelte";
  import type { Category, Conflict, EditScope, Frequency, Occurrence, Priority, Section, Task } from "../../types";
  import { api } from "../../services/api";
  import { settings } from "../../stores/settings.svelte";
  import SegmentedControl from "../../components/form/SegmentedControl.svelte";
  import LineIcon from "../../components/LineIcon.svelte";
  import WeekdayPicker from "./WeekdayPicker.svelte";
  import {
    applyDueDate, buildNewTask, buildTaskUpdate, draftFromTask, FREQUENCY_LABELS, newDraft, nextDueDate, PRIORITIES,
    PRIORITY_LABELS, SECTION_HINTS, SECTION_LABELS, SECTIONS, TITLE_MAX, validateDraft, withFrequency, withSection,
    type DraftErrors, type DueIntent, type MonthMode, type TaskDraft,
  } from "./editorModel";
  import { seriousConflicts, todayString } from "../schedule/scheduleModel";

  /** Debounce for the live schedule-conflict check. */
  const CONFLICT_DEBOUNCE_MS = 250;

  let {
    mode = "create",
    task = undefined,
    occurrence = undefined,
    initialSection = undefined,
    initialDate = undefined,
    compact = false,
    autofocus = true,
    onsaved = undefined,
    oncancel = undefined,
  }: {
    mode?: "create" | "edit";
    task?: Task;
    occurrence?: Occurrence;
    initialSection?: Section;
    /** Productivity date "YYYY-MM-DD" to schedule on (calendar "create task for date"). */
    initialDate?: string;
    /** Compact = inline single-line quick entry with an expander for advanced options. */
    compact?: boolean;
    autofocus?: boolean;
    onsaved?: (t: Task) => void;
    oncancel?: () => void;
  } = $props();

  const uid = Math.random().toString(36).slice(2, 8);
  const id = (k: string) => `te-${uid}-${k}`;

  function defaults(): { section: Section; priority: Priority; recurring: boolean } {
    const t = settings.value?.tasks;
    return {
      section: initialSection ?? t?.defaultSection ?? "daily",
      priority: t?.defaultPriority ?? "normal",
      recurring: t?.defaultRecurring ?? true,
    };
  }
  function isEdit() { return mode === "edit" && !!task; }
  function initialDraft(): TaskDraft {
    return isEdit() && task ? draftFromTask(task) : newDraft(defaults(), initialDate);
  }
  function initialIntent(): DueIntent {
    // Never silently turn an existing recurring task into a one-off.
    return { frequencyChosen: isEdit() && task?.schedule.frequency !== "once", sectionChosen: false, autoOnceFrom: null };
  }
  function initialExpanded() {
    // Open advanced options straight away when editing a task that already uses them.
    if (!isEdit() || !task) return false;
    const s = task.schedule;
    return !!(s.weekdays || s.monthDay != null || s.lastDayOfMonth || s.startDate || s.reminderTime);
  }

  let draft = $state<TaskDraft>(initialDraft());
  let scope = $state<EditScope>("this_and_future");
  let expanded = $state(initialExpanded());
  let errors = $state<DraftErrors>({});
  let apiError = $state<string | null>(null);
  let saving = $state(false);
  let categories = $state<Category[] | null>(null);
  let newCategoryOpen = $state(false);
  let newCategoryName = $state("");
  let newCategoryError = $state<string | null>(null);
  let intent = $state<DueIntent>(initialIntent());
  let conflicts = $state<Conflict[]>([]);
  const today = todayString();

  let titleEl: HTMLInputElement | undefined = $state();
  let newCatEl: HTMLInputElement | undefined = $state();

  const editing = $derived(mode === "edit" && !!task);
  const recurringTask = $derived(!!task && task.schedule.frequency !== "once" && task.schedule.recurring);
  const showScope = $derived(editing && !!occurrence && recurringTask);
  const titleOnly = $derived(showScope && scope === "this_occurrence");
  const weekStart = $derived(settings.value?.general.weekStart ?? 0);
  const showDetails = $derived(!compact || expanded);

  const sectionOptions = SECTIONS.map((s) => ({ value: s, label: SECTION_LABELS[s] }));
  const frequencyOptions = (["daily", "weekly", "monthly", "once"] as Frequency[]).map((f) => ({ value: f, label: FREQUENCY_LABELS[f] }));
  const priorityOptions = PRIORITIES.map((p) => ({ value: p, label: PRIORITY_LABELS[p] }));
  const monthOptions: { value: MonthMode; label: string }[] = [
    { value: "any", label: "Any day" }, { value: "day", label: "On day" }, { value: "last", label: "Last day" },
  ];
  const scopeOptions: { value: EditScope; label: string }[] = [
    { value: "this_occurrence", label: "This occurrence only" }, { value: "this_and_future", label: "This and future" },
  ];
  const periodWord: Record<Section, string> = { daily: "day", weekly: "week", monthly: "month" };
  const monthDays = Array.from({ length: 31 }, (_, i) => i + 1);

  // ---- due date & live schedule conflicts -------------------------------------------------------
  /** Date input is offered for one-offs and for new tasks whose recurrence the user hasn't chosen. */
  const dueDateShown = $derived(draft.frequency === "once" || !intent.frequencyChosen);
  const checkKey = $derived.by(() => {
    if (titleOnly) return "";
    const date = nextDueDate(draft, today, weekStart);
    if (!date) return "";
    return `${date}|${/^([01]\d|2[0-3]):[0-5]\d$/.test(draft.dueTime) ? draft.dueTime : ""}`;
  });
  const serious = $derived(seriousConflicts(conflicts));
  const sameDay = $derived(conflicts.filter((c) => c.kind === "same_day"));
  let checkSeq = 0;

  $effect(() => {
    const key = checkKey;
    const mine = ++checkSeq;
    conflicts = [];
    if (!key) return;
    const [date, time] = key.split("|");
    const timer = setTimeout(async () => {
      try {
        const r = await api.checkDeadline(date, time || null);
        if (mine === checkSeq) conflicts = Array.isArray(r) ? r : [];
      } catch {
        // The schedule is advisory: ignore failures.
      }
    }, CONFLICT_DEBOUNCE_MS);
    return () => clearTimeout(timer);
  });

  function setDueDate(v: string) {
    const r = applyDueDate(draft, v, intent, today, weekStart);
    draft = r.draft;
    intent = r.intent;
    if (errors.dueDate) errors = { ...errors, dueDate: undefined };
  }
  function chooseFrequency(f: Frequency) {
    intent = { ...intent, frequencyChosen: true, autoOnceFrom: null };
    draft = withFrequency(draft, f);
    if (f === "once" && draft.dueDate) setDueDate(draft.dueDate);
  }
  function chooseSection(s: Section) {
    intent = { ...intent, sectionChosen: true };
    set("section", s);
  }
  function clearDue() {
    setDueDate("");
    set("dueTime", "");
  }

  $effect(() => {
    if (autofocus && titleEl) {
      titleEl.focus();
      if (isEdit()) titleEl.select();
    }
  });

  $effect(() => {
    if (showDetails && categories === null) void loadCategories();
  });

  async function loadCategories() {
    categories = [];
    try { categories = await api.listCategories(); } catch { categories = []; }
  }

  function set<K extends keyof TaskDraft>(k: K, v: TaskDraft[K]) {
    draft = { ...draft, [k]: v };
    if (k in errors) errors = { ...errors, [k]: undefined };
  }

  function onCategoryChange(e: Event & { currentTarget: HTMLSelectElement }) {
    const v = e.currentTarget.value;
    if (v === "__new") {
      newCategoryOpen = true;
      newCategoryName = "";
      newCategoryError = null;
      void tick().then(() => newCatEl?.focus());
      return;
    }
    set("categoryId", v === "" ? null : Number(v));
  }

  async function createCategory() {
    const name = newCategoryName.trim();
    if (!name) { newCategoryError = "Enter a name."; return; }
    try {
      const c = await api.createCategory(name, null);
      categories = [...(categories ?? []).filter((x) => x.id !== c.id), c].sort((a, b) => a.name.localeCompare(b.name));
      set("categoryId", c.id);
      newCategoryOpen = false;
    } catch (e) {
      newCategoryError = e instanceof Error ? e.message : String(e);
    }
  }

  function cancelNewCategory() {
    newCategoryOpen = false;
    newCategoryError = null;
  }

  async function save() {
    if (saving) return;
    apiError = null;
    const all = validateDraft(draft);
    const v: DraftErrors = titleOnly ? { title: all.title } : all;
    errors = v;
    const first = (Object.keys(v) as (keyof DraftErrors)[]).find((k) => v[k]);
    if (first) {
      if (first !== "title") expanded = true;
      await tick();
      document.getElementById(id(first))?.focus();
      return;
    }
    saving = true;
    try {
      if (isEdit() && task) {
        const update = buildTaskUpdate(task, draft, showScope ? scope : "this_and_future", occurrence?.id ?? null);
        const saved = update ? await api.updateTask(update) : task;
        onsaved?.(saved);
      } else {
        const created = await api.createTask(buildNewTask(draft));
        // Stay ready for the next entry when the parent keeps the editor open.
        // A one-off made automatically from a due date goes back to the earlier recurrence.
        const keep = intent.autoOnceFrom ?? { section: draft.section, frequency: draft.frequency, recurring: draft.recurring };
        draft = { ...newDraft(defaults(), initialDate), ...keep };
        intent = initialIntent();
        errors = {};
        onsaved?.(created);
        await tick();
        titleEl?.focus();
      }
    } catch (e) {
      apiError = e instanceof Error ? e.message : String(e);
    } finally {
      saving = false;
    }
  }

  function onTitleKey(e: KeyboardEvent) {
    if (e.key === "Enter" && !e.isComposing) { e.preventDefault(); void save(); }
  }
  function onNotesKey(e: KeyboardEvent) {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); void save(); }
  }
  function onNewCatKey(e: KeyboardEvent) {
    if (e.key === "Enter") { e.preventDefault(); e.stopPropagation(); void createCategory(); }
    else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); cancelNewCategory(); }
  }
  function onFormKey(e: KeyboardEvent) {
    if (e.key === "Escape" && !e.defaultPrevented) {
      e.preventDefault();
      e.stopPropagation();
      oncancel?.();
    }
  }
  function onsubmit(e: SubmitEvent) { e.preventDefault(); void save(); }
</script>

{#snippet field(key: string, label: string, body: Snippet, hint?: string)}
  <div class="te-field">
    <label class="te-label" for={id(key)}>{label}</label>
    <div class="te-control">
      {@render body()}
      {#if errors[key as keyof DraftErrors]}<p class="te-field-error" role="alert">{errors[key as keyof DraftErrors]}</p>
      {:else if hint}<p class="te-hint">{hint}</p>{/if}
    </div>
  </div>
{/snippet}

{#snippet notesInput()}
  <textarea
    id={id("notes")} class="te-input te-notes" rows="2" placeholder="Shift+Enter for a new line"
    value={draft.notes} oninput={(e) => set("notes", e.currentTarget.value)} onkeydown={onNotesKey}
  ></textarea>
{/snippet}

{#snippet frequencyInput()}
  {#if compact}
    <select id={id("frequency")} class="te-input te-select" value={draft.frequency}
      onchange={(e) => chooseFrequency(e.currentTarget.value as Frequency)}>
      {#each frequencyOptions as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
    </select>
  {:else}
    <span id={id("frequency")} tabindex="-1"></span>
    <SegmentedControl label="Frequency" size="sm" options={frequencyOptions} value={draft.frequency} onchange={chooseFrequency} />
  {/if}
{/snippet}

{#snippet showInInput()}
  <span id={id("section")} tabindex="-1"></span>
  <SegmentedControl label="Show in section" size="sm" options={sectionOptions} value={draft.section} onchange={chooseSection} />
{/snippet}

{#snippet priorityInput()}
  <span id={id("priority")} tabindex="-1"></span>
  <SegmentedControl label="Priority" size="sm" options={priorityOptions} value={draft.priority} onchange={(p) => set("priority", p)} />
{/snippet}

{#snippet categoryInput()}
  {#if newCategoryOpen}
    <div class="te-inline">
      <input
        id={id("category")} bind:this={newCatEl} class="te-input te-grow" placeholder="New category name" maxlength="60"
        bind:value={newCategoryName} onkeydown={onNewCatKey}
      />
      <button type="button" class="te-btn" onclick={createCategory}>Add</button>
      <button type="button" class="te-btn te-btn-quiet" onclick={cancelNewCategory}>Cancel</button>
    </div>
    {#if newCategoryError}<p class="te-field-error" role="alert">{newCategoryError}</p>{/if}
  {:else}
    <select id={id("category")} class="te-input te-select" value={draft.categoryId == null ? "" : String(draft.categoryId)} onchange={onCategoryChange}>
      <option value="">None</option>
      {#each categories ?? [] as c (c.id)}<option value={String(c.id)}>{c.name}</option>{/each}
      {#if draft.categoryId != null && !(categories ?? []).some((c) => c.id === draft.categoryId)}
        <option value={String(draft.categoryId)}>{task?.categoryName ?? "Current category"}</option>
      {/if}
      <option value="__new">New category…</option>
    </select>
  {/if}
{/snippet}

{#snippet startInput()}
  <input id={id("startDate")} type="date" class="te-input te-date" value={draft.startDate} oninput={(e) => set("startDate", e.currentTarget.value)} />
{/snippet}
{#snippet dueInput()}
  <div class="te-inline">
    {#if dueDateShown}
      <input id={id("dueDate")} type="date" class="te-input te-date" aria-label="Due date"
        value={draft.frequency === "once" ? draft.dueDate : ""}
        oninput={(e) => setDueDate(e.currentTarget.value)} />
    {/if}
    <input id={id("dueTime")} type="time" class="te-input te-time" aria-label="Due time" value={draft.dueTime} oninput={(e) => set("dueTime", e.currentTarget.value)} />
    {#if (draft.frequency === "once" && draft.dueDate) || draft.dueTime}
      <button type="button" class="te-btn te-btn-quiet" aria-label="Clear due date" title="Clear" onclick={clearDue}><LineIcon name="close" size={12} /></button>
    {/if}
  </div>
  {#if !dueDateShown}
    <p class="te-hint">Due time on each scheduled day. <button type="button" class="te-link" onclick={() => chooseFrequency("once")}>Use a date instead (one-off)</button></p>
  {:else if errors.dueDate}<p class="te-field-error" role="alert">{errors.dueDate}</p>
  {:else if errors.dueTime}<p class="te-field-error" role="alert">{errors.dueTime}</p>
  {:else if draft.frequency !== "once"}<p class="te-hint">Optional. A date makes this a one-off task.</p>{/if}
  <div class="te-conflicts" aria-live="polite">
    {#if serious.length}
      <div class="te-warn" role="status">
        <LineIcon name="alert" size={13} />
        <div>
          <strong>Conflicts with your schedule:</strong>
          {#each serious as c, i (i)}<span class="te-warn-msg">{c.message}</span>{/each}
        </div>
      </div>
    {/if}
    {#each sameDay as c, i (i)}<p class="te-hint te-sameday">{c.message}</p>{/each}
  </div>
{/snippet}
{#snippet reminderInput()}
  <input id={id("reminderTime")} type="time" class="te-input te-time" value={draft.reminderTime} oninput={(e) => set("reminderTime", e.currentTarget.value)} />
{/snippet}
{#snippet weekdaysInput()}
  <span id={id("weekdays")} tabindex="-1"></span>
  <WeekdayPicker
    label={draft.frequency === "daily" ? "Only on these weekdays" : "Due on these weekdays"}
    value={draft.weekdays} {weekStart} onchange={(m) => set("weekdays", m)}
  />
{/snippet}
{#snippet monthInput()}
  <div class="te-inline">
    <SegmentedControl label="Day of month" size="sm" options={monthOptions} value={draft.monthMode} onchange={(m) => set("monthMode", m)} />
    {#if draft.monthMode === "day"}
      <select id={id("monthDay")} class="te-input te-select te-narrow" aria-label="Day of month" value={String(draft.monthDay)}
        onchange={(e) => set("monthDay", Number(e.currentTarget.value))}>
        {#each monthDays as d (d)}<option value={String(d)}>{d}</option>{/each}
      </select>
    {:else}
      <span id={id("monthDay")} tabindex="-1"></span>
    {/if}
  </div>
{/snippet}

{#snippet repeatToggle()}
  <div class="te-field">
    <span class="te-label" aria-hidden="true"></span>
    <label class="te-check">
      <input type="checkbox" checked={draft.recurring} onchange={(e) => set("recurring", e.currentTarget.checked)} />
      <span>Repeat every {periodWord[draft.section]}</span>
    </label>
  </div>
{/snippet}

{#snippet basicFields()}
  <div class="te-field">
    <label class="te-label" for={id(dueDateShown ? "dueDate" : "dueTime")}>Due</label>
    <div class="te-control">{@render dueInput()}</div>
  </div>
  {@render field("notes", "Notes", notesInput)}
  {@render field("frequency", "Frequency", frequencyInput)}
  {#if draft.frequency === "once"}
    {#if !compact}{@render field("section", "Show in", showInInput,
      SECTION_HINTS[draft.section] + (draft.dueDate && !intent.sectionChosen ? " (picked from the due date)" : ""))}{/if}
  {:else}
    {@render repeatToggle()}
  {/if}
  {@render field("priority", "Priority", priorityInput)}
  {@render field("category", "Category", categoryInput)}
{/snippet}

{#snippet advancedFields()}
  {@render field("startDate", "Starts", startInput, draft.startDate ? undefined : "Empty = today")}
  {#if draft.frequency === "daily" || draft.frequency === "weekly"}
    {@render field("weekdays", draft.frequency === "daily" ? "Only on" : "Due on", weekdaysInput,
      draft.weekdays ? undefined : draft.frequency === "daily" ? "Every day when none are selected." : "Any day this week when none are selected.")}
  {/if}
  {#if draft.frequency === "monthly"}
    {@render field("monthDay", "Due", monthInput,
      draft.monthMode === "day" && draft.monthDay > 28 ? "Shorter months use their last day." : undefined)}
  {/if}
  {@render field("reminderTime", "Reminder", reminderInput)}
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (Escape-to-cancel for the whole form) -->
<form class="te" class:te-compact={compact} class:te-busy={saving} {onsubmit} onkeydown={onFormKey} novalidate>
  {#if showScope}
    <div class="te-scope">
      <SegmentedControl label="Apply changes to" size="sm" value={scope} onchange={(s) => (scope = s)} options={scopeOptions} />
      {#if titleOnly}<p class="te-hint">Only the title can change for a single occurrence.</p>{/if}
    </div>
  {/if}

  <input
    id={id("title")}
    bind:this={titleEl}
    class="te-input te-title"
    placeholder={compact ? "Add a task" : "Task title"}
    aria-label="Task title"
    aria-invalid={errors.title ? "true" : undefined}
    maxlength={TITLE_MAX}
    autocomplete="off"
    value={draft.title}
    oninput={(e) => set("title", e.currentTarget.value)}
    onkeydown={onTitleKey}
  />
  {#if errors.title}<p class="te-field-error te-title-error" role="alert">{errors.title}</p>{/if}

  {#if compact}
    <div class="te-bar">
      <SegmentedControl label="Section" size="sm" options={sectionOptions} value={draft.section}
        onchange={(s) => { if (draft.frequency === "once") intent = { ...intent, sectionChosen: true }; draft = withSection(draft, s); }} />
      <button type="button" class="te-btn te-btn-quiet te-more" aria-expanded={expanded} onclick={() => (expanded = !expanded)}>
        <span class="te-chev" class:open={expanded}><LineIcon name="chevronRight" size={12} /></span>More
      </button>
      <span class="te-spacer"></span>
      {#if !expanded}<button type="submit" class="te-btn te-btn-primary" disabled={saving}>Add</button>{/if}
    </div>
  {/if}

  {#if showDetails}
    <fieldset class="te-fields" disabled={titleOnly}>
      {@render basicFields()}
      {#if compact}
        {@render advancedFields()}
      {:else}
        <button type="button" class="te-btn te-btn-quiet te-more te-more-full" aria-expanded={expanded} onclick={() => (expanded = !expanded)}>
          <span class="te-chev" class:open={expanded}><LineIcon name="chevronRight" size={12} /></span>More options
        </button>
        {#if expanded}{@render advancedFields()}{/if}
      {/if}
    </fieldset>
  {/if}

  {#if apiError}<p class="te-api-error" role="alert"><LineIcon name="alert" size={14} /><span>{apiError}</span></p>{/if}

  {#if showDetails}
    <div class="te-actions">
      <button type="button" class="te-btn te-btn-quiet" onclick={() => oncancel?.()}>Cancel</button>
      <button type="submit" class="te-btn te-btn-primary" disabled={saving}>{isEdit() ? "Save" : "Add task"}</button>
    </div>
  {/if}
</form>

<style>
  .te {
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--fg, #1f1f1f);
    min-width: 0;
  }
  .te-busy { cursor: progress; }
  .te-input {
    width: 100%;
    min-width: 0;
    border: 1px solid var(--border, rgba(0, 0, 0, 0.16));
    background: var(--bg-input, #fff);
    color: var(--fg, #1f1f1f);
    border-radius: 5px;
    padding: 3px 7px;
    font-size: 0.93em;
    line-height: 1.4;
    outline: none;
    transition: border-color var(--dur, 120ms) var(--ease, ease), box-shadow var(--dur, 120ms) var(--ease, ease);
  }
  .te-input::placeholder { color: var(--fg-muted, #666); opacity: 0.75; }
  .te-input:focus { border-color: var(--accent, #2f6fd6); box-shadow: 0 0 0 1px var(--accent, #2f6fd6); }
  .te-input[aria-invalid="true"] { border-color: var(--danger, #a33b32); }
  .te-title { font-size: 1em; padding: 4px 8px; }
  .te-notes { resize: vertical; min-height: 2.8em; max-height: 10em; font-family: inherit; display: block; }
  .te-select { padding-right: 2px; }
  .te-narrow { width: auto; }
  .te-grow { flex: 1; width: auto; }
  .te-date { width: auto; min-width: 9.5em; }
  .te-time { width: auto; min-width: 6.5em; }
  .te-bar, .te-inline { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .te-spacer { flex: 1; }
  .te-fields { border: 0; margin: 0; padding: 0; min-width: 0; display: flex; flex-direction: column; gap: 6px; }
  .te-fields:disabled { opacity: 0.55; }
  .te-field { display: grid; grid-template-columns: 4.9em minmax(0, 1fr); align-items: start; gap: 6px; }
  .te-label { color: var(--fg-muted, #5f5f5f); font-size: 0.86em; padding-top: 4px; }
  .te-control { min-width: 0; }
  .te-check { display: inline-flex; align-items: center; gap: 6px; font-size: 0.9em; padding: 1px 0; }
  .te-check input { accent-color: var(--accent, #2f6fd6); margin: 0; }
  .te-hint { margin: 3px 0 0; font-size: 0.8em; color: var(--fg-muted, #5f5f5f); }
  .te-field-error { margin: 3px 0 0; font-size: 0.8em; color: var(--danger, #a33b32); }
  .te-title-error { margin-top: -2px; }
  .te-api-error { display: flex; gap: 6px; align-items: flex-start; margin: 0; font-size: 0.84em; color: var(--danger, #a33b32); }
  .te-api-error :global(svg) { flex: none; margin-top: 2px; }
  .te-actions { display: flex; justify-content: flex-end; gap: 6px; margin-top: 2px; }
  .te-btn {
    border: 1px solid var(--border, rgba(0, 0, 0, 0.16));
    background: var(--bg-input, #fff);
    color: var(--fg, #1f1f1f);
    border-radius: 5px;
    padding: 2px 10px;
    font-size: 0.88em;
    line-height: 1.45;
    white-space: nowrap;
  }
  .te-btn:hover:not(:disabled) { border-color: color-mix(in srgb, var(--fg, #1f1f1f) 30%, transparent); }
  .te-btn-quiet { border-color: transparent; background: transparent; color: var(--fg-muted, #5f5f5f); }
  .te-btn-quiet:hover:not(:disabled) { color: var(--fg, #1f1f1f); border-color: transparent; background: color-mix(in srgb, var(--fg, #1f1f1f) 7%, transparent); }
  .te-btn-primary { background: var(--accent, #2f6fd6); border-color: var(--accent, #2f6fd6); color: var(--accent-fg, #fff); }
  .te-btn-primary:hover:not(:disabled) { filter: brightness(1.06); border-color: var(--accent, #2f6fd6); }
  .te-btn:disabled { opacity: 0.6; }
  .te-more { display: inline-flex; align-items: center; gap: 3px; padding-left: 4px; }
  .te-more-full { align-self: flex-start; }
  .te-chev { display: inline-flex; transition: transform var(--dur, 120ms) var(--ease, ease); }
  .te-chev.open { transform: rotate(90deg); }
  .te-scope { display: flex; flex-direction: column; gap: 3px; }
  .te-link { border: 0; background: none; padding: 0; color: var(--accent, #2f6fd6); font: inherit; text-decoration: underline; cursor: pointer; }
  .te-conflicts:empty { display: none; }
  .te-warn {
    display: flex; gap: 6px; align-items: flex-start; margin: 4px 0 0; padding: 4px 7px; border-radius: 5px; font-size: 0.82em;
    color: var(--warn, var(--overdue, #8a6214)); background: color-mix(in srgb, var(--warn, var(--overdue, #8a6214)) 10%, transparent);
  }
  .te-warn :global(svg) { flex: none; margin-top: 2px; }
  .te-warn-msg { display: block; }
  .te-sameday { font-style: italic; }
  .te-compact .te-field { grid-template-columns: 4.9em minmax(0, 1fr); }
</style>
