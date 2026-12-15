// Shared fixtures + api mock factory for master-window tests.
import { vi } from "vitest";
import type {
  AppInfo, BlockInput, Conflict, DayDetail, DayStat, Note, NoteColor, NoteQuery, Occurrence, OverviewStats, ScheduleBlock, ScheduleTemplate, Settings, WeekAgenda, WeekSchedule, WidgetView,
} from "../../src/types";

export function day(date: string, o: Partial<DayStat> = {}): DayStat {
  return { date, scheduled: 0, completed: 0, completedLate: 0, missed: 0, skipped: 0, delayed: 0, pending: 0, rate: null, provisional: false, ...o };
}

export const settingsFixture = (): Settings => ({
  general: { launchOnStartup: false, startWithWidgetVisible: true, minimiseToTray: true, weekStart: 0, dailyResetTime: "04:00", timeFormat: "h24", dateFormat: "ymd", trayClick: "dashboard", closeAction: "hide_to_tray" },
  appearance: { theme: "light", noteColor: "yellow", noteStyle: "dark", highContrast: "system", fontSize: "medium", widgetOpacity: 1, compact: false, showCompleted: true, showProgress: true, animations: true, lcdTint: "sage", pixelTexture: "subtle" },
  widget: { visible: true, locked: false, rememberDimensions: true, showSectionHeadings: true, collapseEmptySections: false, desktopMode: "desktop", collapsedSections: [], opensOn: "daily", size: "medium", tasksOpen: true, noteId: null },
  tasks: { defaultSection: "daily", defaultPriority: "normal", defaultRecurring: true, missedBehavior: "mark_missed", completedOrdering: "in_place" },
  notifications: { enabled: false, taskReminders: true, deadlineReminders: false, deadlineLeadMinutes: 30, overdueReminders: false, dailySummary: false, dailySummaryTime: "08:00", quietHours: false, quietStart: "22:00", quietEnd: "07:00" },
  shortcuts: { quickAdd: "Ctrl+Alt+N", openMaster: "Ctrl+Alt+S", toggleWidget: "Ctrl+Alt+W" },
  data: { autoBackup: true, backupRetention: 7 },
});

export const statsFixture = (o: Partial<OverviewStats> = {}): OverviewStats => ({
  from: "2026-12-06", to: "2026-12-12",
  scheduled: 20, completed: 14, completedOnTime: 12, completedLate: 2, missed: 3, skipped: 1, delayed: 2, delayEvents: 3,
  overdueNow: 1, pending: 2, completionRate: 70, provisional: true, currentStreak: 3, longestStreak: 9,
  daily: [
    day("2026-12-10", { scheduled: 3, completed: 2, missed: 1, rate: 66.7 }),
    day("2026-12-11", { scheduled: 3, completed: 1, missed: 1, skipped: 1, rate: 33.3 }),
    day("2026-12-12", { scheduled: 2, completed: 1, pending: 1, rate: 50, provisional: true }),
  ],
  weekly: [{ weekStart: "2026-12-07", scheduled: 20, completed: 14, rate: 70, provisional: true }],
  categories: [{ categoryId: 1, name: "Health", scheduled: 5, completed: 4, rate: 80 }],
  activity: [],
  recentEvents: [
    { id: 1, taskId: 7, occurrenceId: 70, kind: "completed", atUtc: new Date().toISOString(), title: "Go to the gym", payload: {} },
  ],
  ...o,
});

export const appInfoFixture = (o: Partial<AppInfo> = {}): AppInfo => ({
  version: "0.1.0", buildProfile: "release", target: "x86_64-unknown-linux-gnu", dataDir: "/home/u/.local/share/slate",
  backupDir: "/home/u/.local/share/slate/backups", dbPath: "/home/u/.local/share/slate/slate.db", schemaVersion: 1, dbError: null, ...o,
});

export function occ(id: number, o: Partial<Occurrence> = {}): Occurrence {
  return {
    id, uuid: `u${id}`, taskId: id, title: `Task ${id}`, notes: "", section: "daily", frequency: "daily", priority: "normal", categoryName: null,
    periodStart: "2026-12-10", periodEnd: "2026-12-10", scheduledDate: "2026-12-10", originalDeadlineUtc: "2026-12-11T03:00:00Z",
    effectiveDeadlineUtc: "2026-12-11T03:00:00Z", actionableUntilUtc: "2026-12-11T03:00:00Z", hasDueTime: false, outcome: "completed",
    state: "completed", isOverdue: false, delayCount: 0, completedUtc: "2026-12-10T12:00:00Z", completedLate: false, skippedUtc: null,
    skipReason: null, displayOrder: 0, fromEarlierPeriod: false, taskArchived: false, conflicts: [], ...o,
  };
}

// ---- schedule fixtures (week of Mon 2026-12-07)
export function block(date: string, weekday: number, start: string, end: string, label: string, id: number | null = null, eventId: number | null = null): ScheduleBlock {
  return { id, eventId, date, weekday, start, end, label, color: "slate", startUtc: `${date}T${start}:00Z`, endUtc: `${date}T${end}:00Z` };
}

export const templatesFixture = (): ScheduleTemplate[] => [
  { id: 1, name: "Work weeks", isDefault: true, blocks: [
    { id: 11, weekday: 4, start: "07:00", end: "15:00", label: "Work", color: "slate" },
    { id: 12, weekday: 5, start: "07:00", end: "15:00", label: "Work", color: "slate" },
    { id: 13, weekday: 6, start: "07:00", end: "15:00", label: "Work", color: "slate" },
  ] },
  { id: 2, name: "Uni weeks", isDefault: false, blocks: [{ id: 21, weekday: 0, start: "09:00", end: "12:00", label: "Lectures", color: "slate" }] },
];

export function weekFixture(o: Partial<WeekSchedule> = {}): WeekSchedule {
  return {
    weekMonday: "2026-12-07", source: "default", templateId: 1, templateName: "Work weeks",
    blocks: [
      block("2026-12-11", 4, "07:00", "15:00", "Work"),
      block("2026-12-12", 5, "07:00", "15:00", "Work"),
      block("2026-12-13", 6, "22:00", "02:00", "Night shift"),
    ],
    ...o,
  };
}

export const overlapConflict = (): Conflict => ({
  kind: "overlaps", block: block("2026-12-11", 4, "07:00", "15:00", "Work"), message: "Due 08:00 Fri falls during Work (07:00–15:00)",
});

export function agendaFixture(o: Partial<WeekAgenda> = {}): WeekAgenda {
  return {
    schedule: weekFixture(),
    deadlines: [occ(31, {
      title: "Submit report", frequency: "once", state: "pending", outcome: "pending", completedUtc: null, hasDueTime: true,
      scheduledDate: "2026-12-07", periodStart: "2026-12-07", periodEnd: "2026-12-14",
      effectiveDeadlineUtc: new Date(2026, 11, 11, 8, 0).toISOString(), conflicts: [overlapConflict()],
    })],
    later: [occ(32, {
      title: "Uni assignment", frequency: "once", section: "monthly", state: "pending", outcome: "pending", completedUtc: null,
      scheduledDate: "2026-12-12", periodStart: "2026-12-01", periodEnd: "2027-01-01",
      effectiveDeadlineUtc: new Date(2027, 0, 2, 0, 0).toISOString(),
    })],
    ...o,
  };
}

// ---- sticky notes
export function note(id: number, o: Partial<Note> = {}): Note {
  return {
    id, title: `Note ${id}`, contentHtml: `<div>Note ${id}</div><div>Line two of ${id}</div>`, contentText: `Note ${id}\nLine two of ${id}`,
    color: "yellow", alwaysOnTop: false, tasksOpen: true, open: false, archived: false,
    createdAt: "2026-12-10T09:00:00Z", updatedAt: "2026-12-11T10:30:00Z", archivedAt: null, ...o,
  };
}

export const notesFixture = (): Note[] => [
  note(1, { title: "Shopping list", contentText: "Shopping list\nMilk\nEggs", color: "green", open: true }),
  note(2, { title: "", contentText: "", contentHtml: "", color: "purple" }),
];

/** Every api function as a vi.fn; tests override return values as needed. */
export function makeApiMock() {
  const s = settingsFixture();
  return {
    appInfo: vi.fn(async () => appInfoFixture()),
    platformInfo: vi.fn(async () => ({ os: "linux", sessionType: "wayland", desktopEnvironment: "KDE", trayAvailable: true, globalShortcutsSupported: true, widgetLayerEffective: "keep-below", notes: ["Wayland does not allow desktop-layer windows."] })),
    getSettings: vi.fn(async () => structuredClone(s)),
    updateSettings: vi.fn(async (x: Settings) => x),
    shortcutStatus: vi.fn(async () => []),
    testShortcut: vi.fn(async (action: string, accelerator: string) => ({ action, accelerator, registered: true, error: null as string | null })),
    overviewStats: vi.fn(async () => statsFixture()),
    heatmap: vi.fn(async () => ({ from: "2026-12-10", to: "2026-12-12", days: [day("2026-12-10"), day("2026-12-11"), day("2026-12-12")] })),
    calendarMonth: vi.fn(async (year: number, month: number) => ({ year, month, today: "2026-12-12", days: [] as DayStat[] })),
    listTemplates: vi.fn(async () => templatesFixture()),
    saveTemplate: vi.fn(async (id: number | null, name: string, blocks: BlockInput[], isDefault: boolean): Promise<ScheduleTemplate> =>
      ({ id: id ?? 9, name, isDefault, blocks: blocks.map((b, i) => ({ id: 100 + i, ...b })) })),
    deleteTemplate: vi.fn(async (_id: number) => {}),
    weekSchedule: vi.fn(async (_w: string) => weekFixture()),
    setWeekBlocks: vi.fn(async (_w: string, _b: BlockInput[]) => weekFixture({ source: "custom", templateId: null, templateName: null })),
    applyTemplateToWeeks: vi.fn(async (_w: string, _n: number, _t: number) => [weekFixture({ source: "template" })]),
    resetWeek: vi.fn(async (_w: string) => weekFixture()),
    saveWeekAsTemplate: vi.fn(async (_w: string, name: string) => ({ id: 3, name, isDefault: false, blocks: [] }) as ScheduleTemplate),
    addEvent: vi.fn(async (date: string, start: string, end: string, label: string, _c: string) => ({ ...block(date, 0, start, end, label, null, 77) })),
    deleteEvent: vi.fn(async (_id: number) => {}),
    commitmentsBetween: vi.fn(async (_f: string, _t: string) => [] as ScheduleBlock[]),
    widgetView: vi.fn(async () => ({ productivityDate: "2026-12-10", generatedUtc: "2026-12-10T09:00:00Z", sections: [], commitmentsToday: [] }) as WidgetView),
    checkDeadline: vi.fn(async (_d: string, _t: string | null) => [] as Conflict[]),
    weekAgenda: vi.fn(async (_w: string) => agendaFixture()),
    dayDetail: vi.fn(async (date: string): Promise<DayDetail> => ({ date, stat: day(date), occurrences: [], completedThatDay: [], commitments: [] })),
    queryLibrary: vi.fn(async (q: { page: number; pageSize: number }) => ({ items: [occ(1), occ(2)], total: 312, page: q.page, pageSize: q.pageSize })),
    listCategories: vi.fn(async () => [{ id: 1, name: "Health", color: null }]),
    listTasks: vi.fn(async () => []),
    listBackups: vi.fn(async () => [{ fileName: "slate-2026-12-11.db", path: "/b/slate-2026-12-11.db", kind: "auto", createdUtc: "2026-12-11T06:00:00Z", sizeBytes: 40960, schemaVersion: 1 }]),
    restoreBackup: vi.fn(async (fileName: string) => ({ fileName, path: `/b/${fileName}`, kind: "auto", createdUtc: "2026-12-11T06:00:00Z", sizeBytes: 40960, schemaVersion: 1 })),
    restoreBackupFromFile: vi.fn(async () => null),
    correctOccurrence: vi.fn(async () => occ(1)),
    openDataDir: vi.fn(async () => {}),
    exitApp: vi.fn(async () => {}),
    todayProgress: vi.fn(async () => ({ productivityDate: "2026-12-12", completed: 3, total: 5 })),
    switchToSticky: vi.fn(async () => {}),
    resetWidgetPosition: vi.fn(async () => {}),
    taskDetail: vi.fn(),
    listNotes: vi.fn(async (_q: NoteQuery) => notesFixture()),
    getNote: vi.fn(async (id: number) => note(id)),
    createNote: vi.fn(async (color: NoteColor | null, open: boolean, _near: number | null = null) => note(9, { color: color ?? "yellow", open, title: "", contentText: "" })),
    openNote: vi.fn(async (_id: number) => {}),
    closeNote: vi.fn(async (_id: number) => {}),
    showAllNotes: vi.fn(async () => {}),
    archiveNote: vi.fn(async (id: number) => note(id, { archived: true, open: false, archivedAt: "2026-12-12T10:00:00Z" })),
    restoreNote: vi.fn(async (id: number) => note(id)),
    deleteNote: vi.fn(async (_id: number) => {}),
  };
}
