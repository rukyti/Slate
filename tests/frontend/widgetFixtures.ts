// Shared fixtures and an api mock for widget / editor / quick-add tests.
import { vi } from "vitest";
import type { ChangeEvent, Conflict, NewTask, Note, Occurrence, Priority, Section, Settings, Task, TaskUpdate, WidgetSection, WidgetView } from "../../src/types";

export function occ(p: Partial<Occurrence> & { id: number }): Occurrence {
  return {
    uuid: `u${p.id}`, taskId: p.id, title: `Task ${p.id}`, notes: "", section: "daily", frequency: "daily",
    priority: "normal", categoryName: null, periodStart: "2026-12-12", periodEnd: "2026-12-13",
    scheduledDate: "2026-12-12", originalDeadlineUtc: "2026-12-13T00:00:00Z", effectiveDeadlineUtc: "2026-12-13T00:00:00Z",
    actionableUntilUtc: "2026-12-13T00:00:00Z", hasDueTime: false, outcome: "pending", state: "pending", isOverdue: false,
    delayCount: 0, completedUtc: null, completedLate: false, skippedUtc: null, skipReason: null, displayOrder: p.id,
    fromEarlierPeriod: false, taskArchived: false, conflicts: [],
    ...p,
  };
}

export function section(p: Partial<WidgetSection> & Pick<WidgetSection, "section">): WidgetSection {
  return { items: [], overdue: [], completed: 0, total: 0, periodStart: "2026-12-12", periodEnd: "2026-12-13", ...p };
}

export function widgetView(): WidgetView {
  return {
    productivityDate: "2026-12-12",
    generatedUtc: "2026-12-12T10:00:00Z",
    sections: [
      section({
        section: "daily", completed: 1, total: 3,
        items: [
          occ({ id: 1, title: "Water the plants" }),
          occ({ id: 2, title: "Inbox zero", state: "completed", outcome: "completed", completedUtc: "2026-12-12T09:00:00Z" }),
          occ({ id: 3, title: "Stretch", priority: "urgent" }),
        ],
        overdue: [occ({ id: 9, title: "Old thing", scheduledDate: "2026-12-10", state: "overdue", isOverdue: true })],
      }),
      section({ section: "weekly", completed: 0, total: 1, items: [occ({ id: 4, title: "Review budget", section: "weekly", frequency: "weekly" })] }),
      section({ section: "monthly", completed: 0, total: 0 }),
    ],
    commitmentsToday: [],
  };
}

export function settingsFixture(): Settings {
  return {
    general: { launchOnStartup: false, startWithWidgetVisible: true, minimiseToTray: true, weekStart: 0, dailyResetTime: "04:00", timeFormat: "h24", dateFormat: "dmy", trayClick: "dashboard", closeAction: "hide_to_tray" },
    appearance: { theme: "light", noteColor: "yellow", noteStyle: "dark", highContrast: "system", fontSize: "medium", widgetOpacity: 1, compact: false, showCompleted: true, showProgress: true, animations: true, lcdTint: "sage", pixelTexture: "subtle" },
    widget: { visible: true, locked: false, rememberDimensions: true, showSectionHeadings: true, collapseEmptySections: false, desktopMode: "desktop", collapsedSections: [], opensOn: "daily", size: "medium", tasksOpen: true, noteId: null },
    tasks: { defaultSection: "daily", defaultPriority: "normal", defaultRecurring: true, missedBehavior: "mark_missed", completedOrdering: "in_place" },
    notifications: { enabled: false, taskReminders: false, deadlineReminders: false, deadlineLeadMinutes: 15, overdueReminders: false, dailySummary: false, dailySummaryTime: "08:00", quietHours: false, quietStart: "22:00", quietEnd: "07:00" },
    shortcuts: { quickAdd: "Ctrl+Alt+N", openMaster: "Ctrl+Alt+S", toggleWidget: "Ctrl+Alt+W" },
    data: { autoBackup: true, backupRetention: 7 },
  };
}

export function taskFixture(p: Partial<Task> = {}): Task {
  return {
    id: 1, uuid: "t1", title: "Water the plants", notes: "", section: "daily", priority: "normal", categoryId: null, categoryName: null,
    displayOrder: 1, archivedUtc: null, createdUtc: "2026-12-01T10:00:00Z", updatedUtc: "2026-12-01T10:00:00Z",
    schedule: { frequency: "daily", recurring: true, weekdays: 0, monthDay: null, lastDayOfMonth: false, startDate: null, dueDate: null, dueTime: null, reminderTime: null },
    paused: false,
    ...p,
  };
}

export function noteFixture(p: Partial<Note> = {}): Note {
  return {
    id: 7, title: "", contentHtml: "", contentText: "", color: "yellow", alwaysOnTop: false, tasksOpen: true,
    open: false, archived: false, createdAt: "2026-12-12T10:00:00Z", updatedAt: "2026-12-12T10:00:00Z", archivedAt: null,
    ...p,
  };
}

/** Builds the mocked `api` object; every command is a vi.fn with sensible defaults. */
export function makeApiMock() {
  const changeHandlers: ((e: ChangeEvent) => void)[] = [];
  const api = {
    widgetView: vi.fn(async () => widgetView()),
    getSettings: vi.fn(async () => settingsFixture()),
    updateSettings: vi.fn(async (s: Settings) => s),
    completeOccurrence: vi.fn(async (id: number) => occ({ id, state: "completed" })),
    uncompleteOccurrence: vi.fn(async (id: number) => occ({ id })),
    skipOccurrence: vi.fn(async (id: number) => occ({ id, state: "skipped" })),
    unskipOccurrence: vi.fn(async (id: number) => occ({ id })),
    delayOccurrence: vi.fn(async (id: number) => occ({ id, state: "delayed", effectiveDeadlineUtc: "2026-12-13T14:00:00Z" })),
    undoDelay: vi.fn(async (id: number) => occ({ id })),
    createTask: vi.fn(async (_t: NewTask) => taskFixture({ id: 77 })),
    updateTask: vi.fn(async (_u: TaskUpdate) => taskFixture()),
    getTask: vi.fn(async (id: number) => taskFixture({ id })),
    duplicateTask: vi.fn(async () => taskFixture({ id: 78 })),
    archiveTask: vi.fn(async () => {}),
    restoreTask: vi.fn(async () => {}),
    deleteTask: vi.fn(async () => {}),
    setPriority: vi.fn(async (_id: number, _p: Priority) => {}),
    reorderTasks: vi.fn(async (_s: Section, _ids: number[]) => {}),
    listCategories: vi.fn(async () => [{ id: 5, name: "Home", color: null }]),
    createCategory: vi.fn(async (name: string) => ({ id: 6, name, color: null })),
    openMaster: vi.fn(async (_v: string | null) => {}),
    switchToDashboard: vi.fn(async (_v: string | null) => {}),
    closeQuickAdd: vi.fn(async () => {}),
    setWidgetVisible: vi.fn(async (_visible: boolean) => {}),
    minimizeWidget: vi.fn(async () => {}),
    checkDeadline: vi.fn(async (_date: string, _time: string | null): Promise<Conflict[]> => []),
    getWidgetNote: vi.fn(async (): Promise<Note | null> => null),
    saveWidgetNote: vi.fn(async (html: string) => noteFixture({ id: 40, contentHtml: html })),
  };
  const onChange = vi.fn(async (h: (e: ChangeEvent) => void) => {
    changeHandlers.push(h);
    return () => {};
  });
  return { api, onChange, changeHandlers };
}
