// Master-window navigation state: current view, open task detail panel, editor sheet.
// The sidebar is flat (Overview, Schedule, Tasks, Notes, History, Calendar, Settings). Older view
// names (completed, missed, archive, …) still resolve: they map to a view plus a sub-state
// such as the History status chip or the Tasks archive tab.
import type { Occurrence, StatusFilter, Task } from "../../types";

export const VIEWS = ["overview", "schedule", "tasks", "notes", "history", "calendar", "settings", "search"] as const;
export type View = (typeof VIEWS)[number];

/** Status chips on the History view (null = All). */
export type HistoryStatus = Extract<StatusFilter, "completed" | "missed" | "skipped" | "delayed"> | null;
export type TasksTab = "active" | "archive";
/** Active / Archive tab on the Notes library. */
export type NotesTab = "active" | "archive";
export type SettingsTab = "general" | "notifications" | "data" | "about";

export interface Route {
  view: View;
  /** History status chip, when the route names one. */
  status?: HistoryStatus;
  tasksTab?: TasksTab;
  notesTab?: NotesTab;
  settingsTab?: SettingsTab;
}

const ALIASES: Record<string, Route> = {
  library: { view: "tasks", tasksTab: "active" },
  active: { view: "tasks", tasksTab: "active" },
  archive: { view: "tasks", tasksTab: "archive" },
  archived: { view: "tasks", tasksTab: "archive" },
  completed: { view: "history", status: "completed" },
  missed: { view: "history", status: "missed" },
  skipped: { view: "history", status: "skipped" },
  delayed: { view: "history", status: "delayed" },
  "notes-archive": { view: "notes", notesTab: "archive" },
  stats: { view: "overview" },
  week: { view: "schedule" },
  commitments: { view: "schedule" },
  templates: { view: "schedule" },
  notifications: { view: "settings", settingsTab: "notifications" },
  backup: { view: "settings", settingsTab: "data" },
  backups: { view: "settings", settingsTab: "data" },
  data: { view: "settings", settingsTab: "data" },
  about: { view: "settings", settingsTab: "about" },
};

/** Accepts "tasks", "#tasks", "#/tasks", "library", "completed" … returns null for unknown views. */
export function parseRoute(raw: string | null | undefined): Route | null {
  if (!raw) return null;
  const v = raw.replace(/^#\/?/, "").split(/[?/]/)[0].trim().toLowerCase();
  if ((VIEWS as readonly string[]).includes(v)) {
    const r: Route = { view: v as View };
    if (v === "history") r.status = null;
    if (v === "notes") r.notesTab = "active";
    return r;
  }
  return ALIASES[v] ? { ...ALIASES[v] } : null;
}

export function parseView(raw: string | null | undefined): View | null {
  return parseRoute(raw)?.view ?? null;
}

export interface EditorRequest {
  mode: "create" | "edit";
  task?: Task;
  occurrence?: Occurrence;
  initialDate?: string;
}

export interface NavigatePayload { view?: string; taskId?: number | null; date?: string | null }

class NavStore {
  view = $state<View>("overview");
  /** Task shown in the detail side panel. */
  taskId = $state<number | null>(null);
  /** Date requested for the calendar view. */
  date = $state<string | null>(null);
  /** Global search text (search view). */
  search = $state("");
  editor = $state<EditorRequest | null>(null);
  /** Selected History status chip. */
  historyStatus = $state<HistoryStatus>(null);
  tasksTab = $state<TasksTab>("active");
  notesTab = $state<NotesTab>("active");
  /** Settings group to scroll to (set by old section names such as "backup"; Settings resets it). */
  settingsTab = $state<SettingsTab>("general");

  go(view: View) {
    this.view = view;
    if (view !== "search") this.search = "";
  }

  /** Navigate to a parsed route (view + optional sub-state). */
  route(r: Route) {
    if (r.status !== undefined) this.historyStatus = r.status;
    if (r.tasksTab) this.tasksTab = r.tasksTab;
    if (r.notesTab) this.notesTab = r.notesTab;
    if (r.settingsTab) this.settingsTab = r.settingsTab;
    this.go(r.view);
  }

  /** Navigate by any view name or alias; returns false for unknown names. */
  goTo(raw: string): boolean {
    const r = parseRoute(raw);
    if (r) this.route(r);
    return r != null;
  }

  /** Apply a NAVIGATE_EVENT payload. */
  apply(p: NavigatePayload) {
    if (p.view) this.goTo(p.view);
    if (p.date) this.date = p.date;
    if (p.taskId != null) this.taskId = p.taskId;
  }

  openTask(id: number) { this.taskId = id; }
  closeTask() { this.taskId = null; }
  openEditor(r: EditorRequest) { this.editor = r; }
  closeEditor() { this.editor = null; }
}

export const nav = new NavStore();
