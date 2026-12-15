// Typed wrappers for every Tauri command. This file IS the frontend/backend contract:
// each function maps 1:1 to a `#[tauri::command]` in src-tauri/src/commands with the same
// snake_case name and camelCase argument names. Rust validates all input.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  ActivityEvent, AppInfo, BackupInfo, CalendarMonth, Category, ChangeEvent, DayDetail, DelayChoice,
  ExportResult, Heatmap, ImportReport, LibraryQuery, NewTask, Occurrence, Outcome, OverviewStats, Page,
  PlatformInfo, Priority, Section, Settings, ShortcutAction, ShortcutStatus, StatsRange, Task, TaskDetail,
  TaskListQuery, TaskUpdate, TodayProgress, WidgetView, ErrorPayload,
  BlockInput, Conflict, EventColor, ScheduleBlock, ScheduleTemplate, WeekAgenda, WeekSchedule,
  Note, NoteColor, NoteQuery,
} from "../types";

export class ApiError extends Error {
  constructor(public code: string, message: string) { super(message); }
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    const p = e as Partial<ErrorPayload> | string;
    if (typeof p === "object" && p && "code" in p) throw new ApiError(p.code ?? "unknown", p.message ?? "Unknown error");
    throw new ApiError("unknown", String(e));
  }
}

export const CHANGE_EVENT = "slate://changed";
/** Emitted to the widget when the quick-add shortcut/tray item is used and the widget should open its inline input. */
export const FOCUS_ADD_EVENT = "slate://focus-add";
/** Emitted to the master window to navigate: payload { view: string, taskId?: number, date?: string }. */
export const NAVIGATE_EVENT = "slate://navigate";

export function onChange(handler: (e: ChangeEvent) => void): Promise<UnlistenFn> {
  return listen<ChangeEvent>(CHANGE_EVENT, (ev) => handler(ev.payload));
}

export const api = {
  // ---- app / platform
  appInfo: () => call<AppInfo>("app_info"),
  platformInfo: () => call<PlatformInfo>("platform_info"),

  // ---- widget & occurrences
  widgetView: () => call<WidgetView>("widget_view"),
  todayProgress: () => call<TodayProgress>("today_progress"),
  getOccurrence: (id: number) => call<Occurrence>("get_occurrence", { id }),
  completeOccurrence: (id: number) => call<Occurrence>("complete_occurrence", { id }),
  uncompleteOccurrence: (id: number) => call<Occurrence>("uncomplete_occurrence", { id }),
  skipOccurrence: (id: number, reason: string | null) => call<Occurrence>("skip_occurrence", { id, reason }),
  unskipOccurrence: (id: number) => call<Occurrence>("unskip_occurrence", { id }),
  delayOccurrence: (id: number, choice: DelayChoice, note: string | null) => call<Occurrence>("delay_occurrence", { id, choice, note }),
  undoDelay: (id: number) => call<Occurrence>("undo_delay", { id }),
  correctOccurrence: (id: number, outcome: Outcome) => call<Occurrence>("correct_occurrence", { id, outcome }),

  // ---- tasks
  createTask: (task: NewTask) => call<Task>("create_task", { task }),
  updateTask: (update: TaskUpdate) => call<Task>("update_task", { update }),
  getTask: (id: number) => call<Task>("get_task", { id }),
  listTasks: (query: TaskListQuery) => call<Task[]>("list_tasks", { query }),
  duplicateTask: (id: number) => call<Task>("duplicate_task", { id }),
  archiveTask: (id: number) => call<void>("archive_task", { id }),
  restoreTask: (id: number) => call<void>("restore_task", { id }),
  /** Permanent. UI must confirm first. */
  deleteTask: (id: number) => call<void>("delete_task", { id }),
  setTaskPaused: (id: number, paused: boolean) => call<void>("set_task_paused", { id, paused }),
  setPriority: (id: number, priority: Priority) => call<void>("set_priority", { id, priority }),
  reorderTasks: (section: Section, orderedIds: number[]) => call<void>("reorder_tasks", { section, orderedIds }),
  taskDetail: (id: number) => call<TaskDetail>("task_detail", { id }),

  // ---- categories
  listCategories: () => call<Category[]>("list_categories"),
  createCategory: (name: string, color: string | null) => call<Category>("create_category", { name, color }),
  deleteCategory: (id: number) => call<void>("delete_category", { id }),

  // ---- reporting
  overviewStats: (range: StatsRange) => call<OverviewStats>("overview_stats", { range }),
  heatmap: (days: number) => call<Heatmap>("heatmap", { days }),
  queryLibrary: (query: LibraryQuery) => call<Page>("query_library", { query }),
  calendarMonth: (year: number, month: number) => call<CalendarMonth>("calendar_month", { year, month }),
  dayDetail: (date: string) => call<DayDetail>("day_detail", { date }),
  recentEvents: (limit: number) => call<ActivityEvent[]>("recent_events", { limit }),

  // ---- personal schedule (commitments, weekly templates, conflicts). Dates "YYYY-MM-DD";
  // weekOf may be any date in the week (normalised to its ISO Monday).
  listTemplates: () => call<ScheduleTemplate[]>("list_templates"),
  saveTemplate: (id: number | null, name: string, blocks: BlockInput[], isDefault: boolean) =>
    call<ScheduleTemplate>("save_template", { id, name, blocks, isDefault }),
  deleteTemplate: (id: number) => call<void>("delete_template", { id }),
  weekSchedule: (weekOf: string) => call<WeekSchedule>("week_schedule", { weekOf }),
  setWeekBlocks: (weekOf: string, blocks: BlockInput[]) => call<WeekSchedule>("set_week_blocks", { weekOf, blocks }),
  applyTemplateToWeeks: (weekOf: string, weeks: number, templateId: number) =>
    call<WeekSchedule[]>("apply_template_to_weeks", { weekOf, weeks, templateId }),
  resetWeek: (weekOf: string) => call<WeekSchedule>("reset_week", { weekOf }),
  saveWeekAsTemplate: (weekOf: string, name: string) => call<ScheduleTemplate>("save_week_as_template", { weekOf, name }),
  /** One-off event on a date; shows on top of whatever that week uses. */
  addEvent: (date: string, start: string, end: string, label: string, color: EventColor) =>
    call<ScheduleBlock>("add_event", { date, start, end, label, color }),
  deleteEvent: (id: number) => call<void>("delete_event", { id }),
  commitmentsBetween: (from: string, to: string) => call<ScheduleBlock[]>("commitments_between", { from, to }),

  // ---- sticky notes (free-form; each open note is a window labelled `note-<id>`).
  listNotes: (query: NoteQuery) => call<Note[]>("list_notes", { query }),
  getNote: (id: number) => call<Note>("get_note", { id }),
  /** Creates a note; when `open` it also opens its window (cascaded next to `nearId`'s window if given). */
  createNote: (color: NoteColor | null, open: boolean, nearId: number | null = null) =>
    call<Note>("create_note", { color, open, nearId }),
  /** Autosave. `html` must already be sanitised by the editor; Rust re-checks it and recomputes text. */
  saveNoteContent: (id: number, html: string) => call<Note>("save_note_content", { id, html }),
  setNoteColor: (id: number, color: NoteColor) => call<Note>("set_note_color", { id, color }),
  setNoteAlwaysOnTop: (id: number, onTop: boolean) => call<Note>("set_note_always_on_top", { id, onTop }),
  /** Expands or collapses the note's task section (remembered per note). */
  setNoteTasksOpen: (id: number, open: boolean) => call<Note>("set_note_tasks_open", { id, open }),
  /** Opens the note's window; the main sticky's own note shows the sticky instead. */
  openNote: (id: number) => call<void>("open_note", { id }),
  /** The note holding the main sticky's free text (null until something is written there). */
  getWidgetNote: () => call<Note | null>("get_widget_note"),
  /** Autosave of the main sticky's text; creates its note on the first save. */
  saveWidgetNote: (html: string) => call<Note>("save_widget_note", { html }),
  /** Hides the note window (open=false). Content is kept. */
  closeNote: (id: number) => call<void>("close_note", { id }),
  showAllNotes: () => call<void>("show_all_notes"),
  archiveNote: (id: number) => call<Note>("archive_note", { id }),
  restoreNote: (id: number) => call<Note>("restore_note", { id }),
  /** Permanent delete; only allowed for archived notes. */
  deleteNote: (id: number) => call<void>("delete_note", { id }),
  /** Creates a one-off task from selected note text (title max 200 chars) in the given section. */
  noteTextToTask: (id: number, text: string, section: Section) => call<Task>("note_text_to_task", { id, text, section }),
  /** Live conflict check for the task editor. dueTime "HH:MM" or null for a date-only deadline. */
  checkDeadline: (date: string, dueTime: string | null) => call<Conflict[]>("check_deadline", { date, dueTime }),
  weekAgenda: (weekOf: string) => call<WeekAgenda>("week_agenda", { weekOf }),

  // ---- settings
  getSettings: () => call<Settings>("get_settings"),
  /** Saves, applies side effects (autostart, shortcuts, widget layer/opacity), broadcasts change. */
  updateSettings: (settings: Settings) => call<Settings>("update_settings", { settings }),
  shortcutStatus: () => call<ShortcutStatus[]>("shortcut_status"),
  /** Validate + try to register an accelerator without saving it. */
  testShortcut: (action: ShortcutAction, accelerator: string) => call<ShortcutStatus>("test_shortcut", { action, accelerator }),

  // ---- windows
  openMaster: (view: string | null) => call<void>("open_master", { view }),
  openQuickAdd: () => call<void>("open_quick_add"),
  closeQuickAdd: () => call<void>("close_quick_add"),
  /** Two-state switching: open the dashboard and put the sticky away (it returns when the dashboard closes). */
  switchToDashboard: (view: string | null) => call<void>("switch_to_dashboard", { view }),
  /** Two-state switching: show the sticky and close the dashboard. */
  switchToSticky: () => call<void>("switch_to_sticky"),
  /** Minimise the sticky widget to its taskbar button. */
  minimizeWidget: () => call<void>("minimize_widget"),
  setWidgetVisible: (visible: boolean) => call<void>("set_widget_visible", { visible }),
  resetWidgetPosition: () => call<void>("reset_widget_position"),
  exitApp: () => call<void>("exit_app"),

  // ---- data ownership (paths come from native dialogs opened in Rust)
  backupNow: () => call<BackupInfo>("backup_now"),
  listBackups: () => call<BackupInfo[]>("list_backups"),
  /** Restore a backup listed by list_backups (by file name) — Rust validates and makes a safety backup. UI confirms first. */
  restoreBackup: (fileName: string) => call<BackupInfo>("restore_backup", { fileName }),
  /** Opens a native file picker for a backup file elsewhere; returns null if cancelled. */
  restoreBackupFromFile: () => call<BackupInfo | null>("restore_backup_from_file"),
  exportJson: () => call<ExportResult | null>("export_json"),
  exportCsv: () => call<ExportResult | null>("export_csv"),
  importJson: () => call<ImportReport | null>("import_json"),
  openDataDir: () => call<void>("open_data_dir"),
  openBackupDir: () => call<void>("open_backup_dir"),
};

export type Api = typeof api;
