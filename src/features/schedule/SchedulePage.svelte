<!--
  Master "Schedule" page: weekly commitments (work shifts, classes…) with task deadlines on top,
  week templates, and long-range one-off deadlines ("Coming up later").
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { api, onChange } from "../../services/api";
  import type { BlockInput, ScheduleBlock, ScheduleTemplate, WeekAgenda } from "../../types";
  import { settings } from "../../stores/settings.svelte";
  import { formatDate, formatHm, formatTime } from "../../utils/format";
  import LineIcon from "../../components/LineIcon.svelte";
  import Dialog from "../../components/master/Dialog.svelte";
  import ConfirmDialog from "../../components/master/ConfirmDialog.svelte";
  import BlockEditor from "./BlockEditor.svelte";
  import { nav } from "../dashboard/nav.svelte";
  import {
    addDays, dueProductivityDate, eventColor, formatDayPreview, isoMonday, layoutWeek, placeDeadlines, relativeDays, seriousConflicts,
    sortInputs, sourceLabel, toDatedEvents, toInputs, todayString, validateBlocks, WEEKDAY_SHORT, type BlockErrors, type DatedEvent,
    type Segment,
  } from "./scheduleModel";

  const MAX_WEEKS = 12;
  const INTRO = "Your regular commitments and one-off events. Task deadlines that clash with them are flagged when you create tasks.";

  type Dlg =
    /** `initial`/`initialEvents`: what the week held when the editor opened, to save only what changed. */
    | { kind: "edit-week"; rows: BlockInput[]; initial: BlockInput[]; events: DatedEvent[]; initialEvents: DatedEvent[] }
    | { kind: "delete-event"; seg: Segment }
    | { kind: "apply"; templateId: number | null; weeks: number }
    | { kind: "save-as"; name: string }
    | { kind: "template"; id: number | null; name: string; isDefault: boolean; rows: BlockInput[] }
    | { kind: "delete-template"; t: ScheduleTemplate };

  let today = $state(todayString());
  let monday = $state(isoMonday(nav.date ?? todayString()));
  let agenda = $state<WeekAgenda | null>(null);
  /** Overnight events from the Sunday before this week (they spill into Monday). */
  let carryIn = $state<{ monday: string; blocks: ScheduleBlock[] }>({ monday: "", blocks: [] });
  let templates = $state<ScheduleTemplate[]>([]);
  let error = $state<string | null>(null);
  let dlg = $state<Dlg | null>(null);
  let dlgError = $state<string | null>(null);
  let rowErrors = $state<BlockErrors>({});
  let busy = $state(false);
  let token = 0;

  const resetTime = $derived(settings.value?.general.dailyResetTime ?? "00:00");
  const week = $derived(agenda && agenda.schedule.weekMonday === monday ? agenda : null);
  const layout = $derived(layoutWeek(monday, [...(carryIn.monday === monday ? carryIn.blocks : []), ...(week?.schedule.blocks ?? [])]));
  const marks = $derived(placeDeadlines(monday, week?.deadlines ?? [], resetTime));
  const hours = $derived(Array.from({ length: layout.endHour - layout.startHour }, (_, i) => layout.startHour + i));
  const hasDayDeadlines = $derived(marks.some((m) => m.minute == null));
  const weeklyBlocks = $derived(toInputs(week?.schedule.blocks ?? []));
  const days = $derived(Array.from({ length: 7 }, (_, i) => addDays(monday, i)));
  const isThisWeek = $derived(monday === isoMonday(today));
  const defaultTemplate = $derived(templates.find((t) => t.isDefault) ?? null);

  async function load() {
    const my = ++token;
    today = todayString();
    try {
      const prevSunday = addDays(monday, -1);
      const [a, t, prev] = await Promise.all([
        api.weekAgenda(monday), api.listTemplates(),
        api.commitmentsBetween(prevSunday, prevSunday).catch(() => [] as ScheduleBlock[]),
      ]);
      if (my !== token) return;
      agenda = a;
      carryIn = { monday, blocks: prev ?? [] };
      templates = t;
      error = null;
    } catch (e) {
      if (my === token) error = msg(e);
    }
  }
  function msg(e: unknown) { return e instanceof Error ? e.message : String(e); }

  $effect(() => { void monday; void load(); });

  // NAVIGATE_EVENT with a date jumps to that week.
  $effect(() => {
    const d = nav.date;
    if (d && nav.view === "schedule") { monday = isoMonday(d); nav.date = null; }
  });

  onMount(() => {
    const un = onChange(() => void load());
    return () => { void un.then((f) => f()); };
  });

  function shiftWeek(n: number) { monday = addDays(monday, 7 * n); }

  function open(d: Dlg) { dlg = d; dlgError = null; rowErrors = {}; }
  function close() { dlg = null; dlgError = null; rowErrors = {}; }

  async function run(fn: () => Promise<unknown>) {
    busy = true;
    dlgError = null;
    try {
      await fn();
      close();
      await load();
    } catch (e) {
      dlgError = msg(e);
    } finally {
      busy = false;
    }
  }

  function checkRows(rows: BlockInput[]): boolean {
    rowErrors = validateBlocks(rows);
    return Object.keys(rowErrors).length === 0;
  }
  const cleanRows = (rows: BlockInput[]) => sortInputs(rows.map((r) => ({ ...r, label: r.label.trim() })));

  const rowsKey = (rows: BlockInput[]) => cleanRows(rows).map((r) => [r.weekday, r.start, r.end, r.color, r.label].join(" ")).join("\n");

  function openEditWeek() {
    const rows = sortInputs(weeklyBlocks);
    const events = toDatedEvents(week?.schedule.blocks ?? []);
    open({ kind: "edit-week", rows, initial: rows, events, initialEvents: events });
  }
  /**
   * Weekly rows are written only when they changed, so adding an exam to a week that uses the
   * default template keeps it on the default. Each step updates the dialog state, so a retry
   * after a failure does not repeat what already went through.
   */
  function saveWeek(d: Extract<Dlg, { kind: "edit-week" }>) {
    if (!checkRows(d.rows)) return;
    void run(async () => {
      if (rowsKey(d.rows) !== rowsKey(d.initial)) {
        await api.setWeekBlocks(monday, cleanRows(d.rows));
        d.initial = d.rows;
      }
      const kept = new Set(d.events.map((e) => e.eventId));
      for (const e of d.initialEvents.filter((e) => !kept.has(e.eventId))) {
        await api.deleteEvent(e.eventId as number);
        d.initialEvents = d.initialEvents.filter((x) => x !== e);
      }
      const added = d.events.filter((e) => e.eventId == null);
      for (const e of added) e.eventId = (await api.addEvent(e.date, e.start, e.end, e.label, e.color)).eventId;
      // An event typed for another week: show that week.
      if (added.length && !added.some((e) => isoMonday(e.date) === monday)) monday = isoMonday(added[0].date);
    });
  }
  function applyTemplate(templateId: number | null, weeks: number) {
    if (templateId == null) { dlgError = "Choose a template."; return; }
    const n = Math.round(weeks);
    if (!(n >= 1 && n <= MAX_WEEKS)) { dlgError = `Choose 1 to ${MAX_WEEKS} weeks.`; return; }
    void run(() => api.applyTemplateToWeeks(monday, n, templateId));
  }
  function saveAs(name: string) {
    if (!name.trim()) { dlgError = "Enter a name."; return; }
    void run(() => api.saveWeekAsTemplate(monday, name.trim()));
  }
  function saveTemplate(d: Extract<Dlg, { kind: "template" }>) {
    if (!d.name.trim()) { dlgError = "Enter a name."; return; }
    if (!checkRows(d.rows)) return;
    void run(() => api.saveTemplate(d.id, d.name.trim(), cleanRows(d.rows), d.isDefault));
  }
  async function makeDefault(t: ScheduleTemplate) {
    try {
      await api.saveTemplate(t.id, t.name, toInputs(t.blocks), true);
      await load();
    } catch (e) { error = msg(e); }
  }
  async function resetWeek() {
    try {
      await api.resetWeek(monday);
      await load();
    } catch (e) { error = msg(e); }
  }

  // Positions are percentages of the visible hour span, so the grid follows the window height.
  const span = $derived((layout.endHour - layout.startHour) * 60);
  function pct(minute: number) { return ((minute - layout.startHour * 60) / span) * 100; }
  function segStyle(startMin: number, endMin: number, lane: number, lanes: number) {
    const h = ((endMin - startMin) / span) * 100;
    return `top:${pct(startMin)}%;height:max(16px, ${h}%);left:calc(${(lane / lanes) * 100}% + 2px);width:calc(${100 / lanes}% - 4px)`;
  }
  function markTop(minute: number) { return `top:${pct(minute)}%`; }
  function conflictText(cs: WeekAgenda["deadlines"][number]["conflicts"]) { return seriousConflicts(cs).map((c) => c.message).join("\n"); }
</script>

<section class="view view-schedule" aria-labelledby="sch-title">
  <div class="sch-main">
    <header class="view-head sch-head-row">
      <h1 id="sch-title">Schedule</h1>
      <span class="sch-info muted" role="img" aria-label={INTRO} title={INTRO}><LineIcon name="info" size={14} /></span>
      <div class="toolbar cal-nav">
        <button type="button" class="icon-btn" aria-label="Previous week" onclick={() => shiftWeek(-1)}><LineIcon name="chevronLeft" size={16} /></button>
        <span class="cal-month" aria-live="polite">Week of {formatDate(monday)}</span>
        <button type="button" class="icon-btn" aria-label="Next week" onclick={() => shiftWeek(1)}><LineIcon name="chevronRight" size={16} /></button>
        <button type="button" class="btn btn-sm" disabled={isThisWeek} onclick={() => (monday = isoMonday(todayString()))}>This week</button>
      </div>
      <span class="sch-spacer"></span>
      <div class="toolbar sch-sourcebar">
        <span class="sch-source" data-testid="week-source">{week ? sourceLabel(week.schedule) : "Loading…"}</span>
        <button type="button" class="btn btn-sm" disabled={!templates.length}
          onclick={() => open({ kind: "apply", templateId: week?.schedule.templateId ?? defaultTemplate?.id ?? templates[0]?.id ?? null, weeks: 1 })}>Apply template…</button>
        <button type="button" class="btn btn-sm" disabled={!week || week.schedule.source === "default" || week.schedule.source === "empty"} onclick={resetWeek}>Reset to default</button>
        <button type="button" class="btn btn-sm" disabled={!week || !weeklyBlocks.length} onclick={() => open({ kind: "save-as", name: "" })}>Save as template…</button>
        <button type="button" class="btn btn-sm btn-primary" disabled={!week} onclick={openEditWeek}>
          <LineIcon name="edit" size={14} /> Edit week
        </button>
      </div>
    </header>
    {#if error}<p class="banner banner-error" role="alert">{error}</p>{/if}

    <div class="sch-grid" role="table" aria-label="Week of {formatDate(monday)}">
      <div class="sch-row sch-heads" role="row">
        <span class="sch-axis-head" role="columnheader"></span>
        {#each days as d, i (d)}
          <span class="sch-head" class:today={d === today} role="columnheader">{WEEKDAY_SHORT[i]} <span class="muted">{formatDate(d)}</span></span>
        {/each}
      </div>
      {#if hasDayDeadlines}
        <div class="sch-row sch-strip" role="row">
          <span class="sch-axis-head muted small" role="rowheader">Due</span>
          {#each days as d, i (d)}
            <div class="sch-strip-cell" role="cell">
              {#each marks.filter((m) => m.day === i && m.minute == null) as m (m.occ.id)}
                <button type="button" class="sch-due" class:conflict={m.conflict} title={m.conflict ? conflictText(m.occ.conflicts) : "Due by end of day"} onclick={() => nav.openTask(m.occ.taskId)}>
                  {#if m.conflict}<LineIcon name="alert" size={11} />{/if}<span>{m.occ.title}</span>
                </button>
              {/each}
            </div>
          {/each}
        </div>
      {/if}
      <div class="sch-row sch-body" role="row" style:--hours={hours.length}>
        <div class="sch-axis" role="rowheader">
          {#each hours as h (h)}<span class="sch-hour" style:top="{pct(h * 60)}%">{formatHm(`${String(h).padStart(2, "0")}:00`)}</span>{/each}
        </div>
        {#each days as d, i (d)}
          <div class="sch-col" class:today={d === today} role="cell" data-date={d}>
            {#each hours as h (h)}<span class="sch-line" style:top="{pct(h * 60)}%"></span>{/each}
            {#each layout.segments.filter((s) => s.day === i) as s (s.key)}
              <div class="sch-block" class:cont-next={s.continuesNext} class:cont-prev={s.continuedFrom} class:dated={s.eventId != null}
                style={segStyle(s.startMin, s.endMin, s.lane, s.lanes)} style:--swatch={eventColor(s.color).swatch} style:--edge={eventColor(s.color).edge}
                title="{s.label} {formatHm(s.start)}–{formatHm(s.end)}{s.continuedFrom ? ' (from the day before)' : ''}{s.eventId != null ? ' · one-off' : ''}{s.color !== 'slate' ? ` · ${eventColor(s.color).label}` : ''}">
                <span class="sch-block-label">{s.label}</span>
                <span class="sch-block-time">{s.continuedFrom ? "…" : ""}{formatHm(s.start)}–{formatHm(s.end)}{s.continuesNext ? " →" : ""}</span>
                {#if s.eventId != null}
                  <button type="button" class="sch-block-del" aria-label="Delete {s.label}" title="Delete this event" onclick={() => open({ kind: "delete-event", seg: s })}><LineIcon name="close" size={11} /></button>
                {/if}
              </div>
            {/each}
            {#each marks.filter((m) => m.day === i && m.minute != null) as m (m.occ.id)}
              <button type="button" class="sch-mark" class:conflict={m.conflict} style={markTop(m.minute ?? 0)}
                title={m.conflict ? conflictText(m.occ.conflicts) : `Due ${formatTime(m.occ.effectiveDeadlineUtc)}`} onclick={() => nav.openTask(m.occ.taskId)}>
                {#if m.conflict}<LineIcon name="alert" size={11} />{/if}
                <span class="sch-mark-time">{formatTime(m.occ.effectiveDeadlineUtc)}</span><span class="sch-mark-title">{m.occ.title}</span>
              </button>
            {/each}
          </div>
        {/each}
      </div>
    </div>
  </div>

  <div class="sch-lower">
    <section class="panel" aria-labelledby="sch-later">
      <h2 id="sch-later">Coming up later</h2>
      {#if !week || week.later.length === 0}
        <p class="muted small">No one-off tasks due after this week. Give a task a due date to see it here.</p>
      {:else}
        <ul class="day-list sch-later">
          {#each week.later as o (o.id)}
            {@const due = dueProductivityDate(o, resetTime)}
            <li>
              <button type="button" class="link-row" onclick={() => nav.openTask(o.taskId)}>
                <span>{o.title}</span>
                <span class="muted small">Due {formatDate(due, { weekday: true, year: due.slice(0, 4) !== today.slice(0, 4) })}{o.hasDueTime ? ` ${formatTime(o.effectiveDeadlineUtc)}` : ""} · {relativeDays(due, today)}</span>
                {#if seriousConflicts(o.conflicts).length}<span class="pill pill-delayed" title={conflictText(o.conflicts)}>Clash</span>{/if}
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    <section class="panel" aria-labelledby="sch-templates">
      <h2 id="sch-templates">Templates</h2>
      {#if templates.length === 0}
        <p class="muted small">No templates yet. A template is a typical week (e.g. “Work weeks”) you can reuse.</p>
      {:else}
        <ul class="sch-tpl-list">
          {#each templates as t (t.id)}
            <li>
              <label class="sch-tpl-default" title="Default template: used for weeks you haven't customised">
                <input type="radio" name="default-template" checked={t.isDefault} onchange={() => void makeDefault(t)} aria-label="Use {t.name} as default" />
              </label>
              <span class="sch-tpl-name">{t.name}{#if t.isDefault}<span class="tag">Default</span>{/if}</span>
              <span class="muted small">{t.blocks.length} {t.blocks.length === 1 ? "block" : "blocks"}</span>
              <button type="button" class="btn btn-sm btn-ghost" onclick={() => open({ kind: "template", id: t.id, name: t.name, isDefault: t.isDefault, rows: sortInputs(toInputs(t.blocks)) })}>Edit</button>
              <button type="button" class="btn btn-sm btn-ghost btn-danger-ghost" onclick={() => open({ kind: "delete-template", t })}>Delete</button>
            </li>
          {/each}
        </ul>
      {/if}
      <button type="button" class="btn btn-sm" onclick={() => open({ kind: "template", id: null, name: "", isDefault: templates.length === 0, rows: [] })}>
        <LineIcon name="plus" size={14} /> New template
      </button>
    </section>
  </div>
</section>

{#if dlg?.kind === "edit-week"}
  {@const d = dlg}
  <Dialog title="Edit week of {formatDate(monday)}" onclose={close} width={620}>
    <p class="muted small dlg-msg">Weekly changes apply to this week only. One-off events stay on their date whatever the week uses.</p>
    <BlockEditor bind:rows={d.rows} bind:dated={d.events} errors={rowErrors} />
    {#if dlgError}<p class="field-error" role="alert">{dlgError}</p>{/if}
    {#snippet footer()}
      <button type="button" class="btn" onclick={close} disabled={busy}>Cancel</button>
      <button type="button" class="btn btn-primary" onclick={() => saveWeek(d)} disabled={busy}>Save week</button>
    {/snippet}
  </Dialog>
{:else if dlg?.kind === "delete-event"}
  {@const seg = dlg.seg}
  <ConfirmDialog
    title="Delete event?" danger confirmLabel="Delete"
    message="“{seg.label}” on {formatDayPreview(addDays(monday, seg.continuedFrom ? seg.day - 1 : seg.day))} will be deleted."
    onconfirm={async () => { try { await api.deleteEvent(seg.eventId as number); close(); await load(); } catch (e) { close(); error = msg(e); } }}
    oncancel={close}
  />
{:else if dlg?.kind === "apply"}
  {@const d = dlg}
  <Dialog title="Apply template" onclose={close} width={400}>
    <div class="sch-form">
      <label class="field">Template
        <select bind:value={d.templateId} data-autofocus>
          {#each templates as t (t.id)}<option value={t.id}>{t.name}{t.isDefault ? " (default)" : ""}</option>{/each}
        </select>
      </label>
      <label class="field">Weeks, starting with the week of {formatDate(monday)}
        <select bind:value={d.weeks} aria-label="Number of weeks">
          {#each Array.from({ length: MAX_WEEKS }, (_, i) => i + 1) as n (n)}<option value={n}>{n === 1 ? "This week only" : `This and the next ${n - 1} ${n === 2 ? "week" : "weeks"} (${n})`}</option>{/each}
        </select>
      </label>
      <p class="muted small">Replaces the schedule of those weeks with a copy of the template.</p>
    </div>
    {#if dlgError}<p class="field-error" role="alert">{dlgError}</p>{/if}
    {#snippet footer()}
      <button type="button" class="btn" onclick={close} disabled={busy}>Cancel</button>
      <button type="button" class="btn btn-primary" onclick={() => applyTemplate(d.templateId, d.weeks)} disabled={busy}>Apply</button>
    {/snippet}
  </Dialog>
{:else if dlg?.kind === "save-as"}
  {@const d = dlg}
  <Dialog title="Save week as template" onclose={close} width={400}>
    <label class="field">Template name<input type="text" maxlength="60" bind:value={d.name} placeholder="e.g. Work weeks" data-autofocus /></label>
    {#if dlgError}<p class="field-error" role="alert">{dlgError}</p>{/if}
    {#snippet footer()}
      <button type="button" class="btn" onclick={close} disabled={busy}>Cancel</button>
      <button type="button" class="btn btn-primary" onclick={() => saveAs(d.name)} disabled={busy}>Save template</button>
    {/snippet}
  </Dialog>
{:else if dlg?.kind === "template"}
  {@const d = dlg}
  <Dialog title={d.id == null ? "New template" : "Edit template"} onclose={close} width={620}>
    <div class="sch-form">
      <label class="field">Name<input type="text" maxlength="60" bind:value={d.name} placeholder="e.g. Work weeks" data-autofocus /></label>
      <label class="inline-field"><input type="checkbox" bind:checked={d.isDefault} /> Default: use for every week I haven't customised</label>
      <BlockEditor bind:rows={d.rows} errors={rowErrors} />
    </div>
    {#if dlgError}<p class="field-error" role="alert">{dlgError}</p>{/if}
    {#snippet footer()}
      <button type="button" class="btn" onclick={close} disabled={busy}>Cancel</button>
      <button type="button" class="btn btn-primary" onclick={() => saveTemplate(d)} disabled={busy}>Save template</button>
    {/snippet}
  </Dialog>
{:else if dlg?.kind === "delete-template"}
  {@const t = dlg.t}
  <ConfirmDialog
    title="Delete template?" danger confirmLabel="Delete"
    message="“{t.name}” will be deleted. Weeks already copied from it keep their blocks."
    onconfirm={async () => { await api.deleteTemplate(t.id); close(); await load(); }}
    oncancel={close}
  />
{/if}
