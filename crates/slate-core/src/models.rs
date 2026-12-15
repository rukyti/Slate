//! Shared data contract between Rust and TypeScript.
//!
//! Every type here derives `ts_rs::TS`; `cargo test -p slate-core export_bindings`
//! regenerates `src/types/bindings/*.ts` (see `scripts/gen-bindings.sh`).
//! Field names are camelCase on the wire; enum values are snake_case strings.
//! Dates (`NaiveDate`) are productivity dates "YYYY-MM-DD"; instants are UTC RFC 3339.
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub type Id = i64;

macro_rules! str_enum {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $variant:ident = $s:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
        #[serde(rename_all = "snake_case")]
        #[ts(export)]
        pub enum $name { $($(#[$vm])* $variant),+ }
        impl $name {
            pub fn as_str(self) -> &'static str { match self { $(Self::$variant => $s),+ } }
            pub fn parse(s: &str) -> Option<Self> { match s { $($s => Some(Self::$variant),)+ _ => None } }
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(self.as_str()) }
        }
    };
}

str_enum!(
    /// Which widget section a task is displayed in.
    Section { Daily = "daily", Weekly = "weekly", Monthly = "monthly" }
);
str_enum!(
    /// How often a task recurs. `Once` = one-off task shown in its `Section`.
    Frequency { Daily = "daily", Weekly = "weekly", Monthly = "monthly", Once = "once" }
);
str_enum!(
    /// Stored outcome of an occurrence. Overdue/delayed are *derived*, not stored here.
    Outcome { Pending = "pending", Completed = "completed", Skipped = "skipped", Missed = "missed", Cancelled = "cancelled" }
);
str_enum!(
    /// Display state derived from outcome + deadlines + delay history.
    OccurrenceState { Pending = "pending", Overdue = "overdue", Delayed = "delayed", Completed = "completed", Skipped = "skipped", Missed = "missed", Cancelled = "cancelled" }
);
str_enum!(
    Priority { Low = "low", Normal = "normal", High = "high", Urgent = "urgent" }
);
str_enum!(
    EventKind {
        Created = "created", Edited = "edited", ScheduleChanged = "schedule_changed",
        Completed = "completed", Uncompleted = "uncompleted", Skipped = "skipped", Unskipped = "unskipped",
        Delayed = "delayed", DelayUndone = "delay_undone", Missed = "missed", Cancelled = "cancelled",
        PriorityChanged = "priority_changed", Archived = "archived", Restored = "restored", Corrected = "corrected"
    }
);
str_enum!(
    /// Behaviour when an occurrence reaches the end of its period unresolved.
    MissedBehavior { MarkMissed = "mark_missed", CarryForward = "carry_forward", KeepOverdue = "keep_overdue" }
);
str_enum!(CompletedOrdering { InPlace = "in_place", Bottom = "bottom" });
str_enum!(ThemeMode { System = "system", Light = "light", Dark = "dark" });
str_enum!(
    /// Body of the sticky windows: charcoal with a colour bar, tinted with the note colour, or
    /// following the app theme (light = colour, dark = charcoal).
    NoteStyle { Dark = "dark", Color = "color", Theme = "theme" }
);
str_enum!(
    /// In-app high contrast; `System` follows the OS "increase contrast" preference.
    ContrastMode { Off = "off", On = "on", System = "system" }
);
str_enum!(
    /// LCD screen tint of the Retro design.
    LcdTint { Sage = "sage", Grey = "grey", Amber = "amber" }
);
str_enum!(PixelTexture { Off = "off", Subtle = "subtle", Full = "full" });
str_enum!(WidgetSize { Small = "small", Medium = "medium", Large = "large" });
str_enum!(
    /// What a left click on the tray icon opens.
    TrayClick { Dashboard = "dashboard", Widget = "widget", QuickAdd = "quick_add" }
);
str_enum!(
    /// What the dashboard's close button does.
    CloseAction { HideToTray = "hide_to_tray", Quit = "quit" }
);
str_enum!(FontSize { Small = "small", Medium = "medium", Large = "large" });
str_enum!(TimeFormat { System = "system", H24 = "h24", H12 = "h12" });
str_enum!(DateFormat { System = "system", Dmy = "dmy", Mdy = "mdy", Ymd = "ymd" });
str_enum!(
    /// `desktop`: best available desktop-layer integration for the platform.
    /// `bottom`: plain "keep below other windows" hint only.
    /// `normal`: ordinary non-topmost window.
    DesktopMode { Desktop = "desktop", Bottom = "bottom", Normal = "normal" }
);
str_enum!(BackupKind { Auto = "auto", Manual = "manual", Safety = "safety" });
str_enum!(ShortcutAction { QuickAdd = "quick_add", OpenMaster = "open_master", ToggleWidget = "toggle_widget" });

impl Priority {
    pub fn from_i64(v: i64) -> Self {
        match v {
            0 => Self::Low,
            2 => Self::High,
            3 => Self::Urgent,
            _ => Self::Normal,
        }
    }
    pub fn to_i64(self) -> i64 {
        match self {
            Self::Low => 0,
            Self::Normal => 1,
            Self::High => 2,
            Self::Urgent => 3,
        }
    }
}

/// Weekday bitmask helper: bit 0 = Monday ... bit 6 = Sunday.
pub fn weekday_bit(d: chrono::Weekday) -> u8 {
    1 << d.num_days_from_monday()
}

// ---------------------------------------------------------------- tasks

/// A task's schedule (one schedule revision).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ScheduleSpec {
    pub frequency: Frequency,
    /// Recurs each period. Always false for `Once`.
    pub recurring: bool,
    /// Bitmask, bit0 = Monday. Daily: only these weekdays (0 = every day).
    /// Weekly: one occurrence per selected weekday, due that day (0 = due by week end).
    pub weekdays: u8,
    /// Monthly: day of month (clamped to the last valid day in shorter months).
    pub month_day: Option<u8>,
    /// Monthly: due on the last day of the month (overrides month_day).
    pub last_day_of_month: bool,
    /// First productivity date the task may occur. None = today (on create).
    pub start_date: Option<NaiveDate>,
    /// One-off: optional due date.
    pub due_date: Option<NaiveDate>,
    /// Optional deadline time "HH:MM" on the scheduled/due day.
    pub due_time: Option<String>,
    /// Optional reminder time "HH:MM" on the scheduled day.
    pub reminder_time: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NewTask {
    pub title: String,
    #[serde(default)]
    pub notes: String,
    pub section: Section,
    pub priority: Priority,
    pub category_id: Option<Id>,
    pub schedule: ScheduleSpec,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum EditScope {
    /// Change only the given occurrence's snapshot (title/deadline). Definition untouched.
    ThisOccurrence,
    /// Change the definition and every not-yet-touched occurrence from the given occurrence on.
    ThisAndFuture,
}

/// Partial update. `None` fields are left unchanged.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TaskUpdate {
    pub task_id: Id,
    pub scope: EditScope,
    /// Required for `ThisOccurrence`; optional anchor for `ThisAndFuture`.
    pub occurrence_id: Option<Id>,
    pub title: Option<String>,
    pub notes: Option<String>,
    pub section: Option<Section>,
    pub priority: Option<Priority>,
    pub category_id: Option<Id>,
    /// When true the category is removed (category_id is ignored).
    #[serde(default)]
    pub clear_category: bool,
    pub schedule: Option<ScheduleSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Task {
    pub id: Id,
    pub uuid: String,
    pub title: String,
    pub notes: String,
    pub section: Section,
    pub priority: Priority,
    pub category_id: Option<Id>,
    pub category_name: Option<String>,
    pub display_order: i64,
    pub archived_utc: Option<DateTime<Utc>>,
    pub created_utc: DateTime<Utc>,
    pub updated_utc: DateTime<Utc>,
    /// Current (latest) schedule revision.
    pub schedule: ScheduleSpec,
    pub paused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ScheduleRevision {
    pub id: Id,
    pub effective_from: NaiveDate,
    pub active: bool,
    pub schedule: ScheduleSpec,
    pub title_snapshot: String,
    pub created_utc: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Category {
    pub id: Id,
    pub name: String,
    pub color: Option<String>,
}

// ---------------------------------------------------------------- occurrences

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Occurrence {
    pub id: Id,
    pub uuid: String,
    pub task_id: Id,
    /// Title as it was when scheduled (history is preserved across edits).
    pub title: String,
    pub notes: String,
    pub section: Section,
    pub frequency: Frequency,
    pub priority: Priority,
    pub category_name: Option<String>,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub scheduled_date: NaiveDate,
    pub original_deadline_utc: DateTime<Utc>,
    pub effective_deadline_utc: DateTime<Utc>,
    pub actionable_until_utc: DateTime<Utc>,
    pub has_due_time: bool,
    pub outcome: Outcome,
    /// Derived display state at the time of the query.
    pub state: OccurrenceState,
    pub is_overdue: bool,
    pub delay_count: i64,
    pub completed_utc: Option<DateTime<Utc>>,
    pub completed_late: bool,
    pub skipped_utc: Option<DateTime<Utc>>,
    pub skip_reason: Option<String>,
    pub display_order: i64,
    /// True when this occurrence belongs to an earlier period than the current one
    /// (e.g. delayed into the next period, or carried forward).
    pub from_earlier_period: bool,
    pub task_archived: bool,
    /// Schedule conflicts for this occurrence's effective deadline. Filled only for pending
    /// occurrences in `widget_view` and `week_agenda`; empty elsewhere.
    pub conflicts: Vec<Conflict>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WidgetSection {
    pub section: Section,
    /// Current-period occurrences (and delayed/carried ones that are still actionable).
    pub items: Vec<Occurrence>,
    /// Older unresolved occurrences grouped behind an expandable "overdue" row.
    pub overdue: Vec<Occurrence>,
    pub completed: u32,
    pub total: u32,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WidgetView {
    pub productivity_date: NaiveDate,
    pub generated_utc: DateTime<Utc>,
    pub sections: Vec<WidgetSection>,
    /// Today's schedule commitments (e.g. "Work 09:00-17:00"), sorted by start.
    pub commitments_today: Vec<ScheduleBlock>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", tag = "kind")]
#[ts(export)]
pub enum DelayChoice {
    OneHour,
    ThreeHours,
    /// Same time-of-deadline on the next productivity day (end of tomorrow if no due time).
    Tomorrow,
    /// Same weekday next week.
    NextWeek,
    Custom {
        until_utc: DateTime<Utc>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ActivityEvent {
    pub id: Id,
    pub task_id: Id,
    pub occurrence_id: Option<Id>,
    pub kind: EventKind,
    pub at_utc: DateTime<Utc>,
    /// Title snapshot of the occurrence/task for display.
    pub title: String,
    /// Kind-specific JSON payload, e.g. `{"from": "...", "to": "...", "note": "..."}` for delays.
    #[ts(type = "Record<string, unknown>")]
    pub payload: serde_json::Value,
}

// ---------------------------------------------------------------- library / detail

str_enum!(LibrarySort { Created = "created", Completed = "completed", Deadline = "deadline", Priority = "priority", Alphabetical = "alphabetical", Delays = "delays", Manual = "manual", Scheduled = "scheduled" });
str_enum!(
    /// Status filter for the library. `Delayed` = delay_count > 0; `Overdue` = pending past deadline.
    StatusFilter { Pending = "pending", Overdue = "overdue", Completed = "completed", Missed = "missed", Delayed = "delayed", Skipped = "skipped" }
);

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct LibraryQuery {
    pub text: Option<String>,
    pub category_id: Option<Id>,
    pub frequency: Option<Frequency>,
    pub status: Option<StatusFilter>,
    pub priority: Option<Priority>,
    pub scheduled_from: Option<NaiveDate>,
    pub scheduled_to: Option<NaiveDate>,
    pub completed_from: Option<NaiveDate>,
    pub completed_to: Option<NaiveDate>,
    pub task_id: Option<Id>,
    pub sort: Option<LibrarySort>,
    pub descending: bool,
    /// 0-based.
    pub page: u32,
    /// Clamped to 1..=200, default 50.
    pub page_size: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, concrete(T = Occurrence))]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: u64,
    pub page: u32,
    pub page_size: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct TaskListQuery {
    pub text: Option<String>,
    pub section: Option<Section>,
    pub category_id: Option<Id>,
    pub archived: bool,
    pub sort: Option<LibrarySort>,
    pub descending: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TaskDetail {
    pub task: Task,
    pub revisions: Vec<ScheduleRevision>,
    /// Next occurrence date per the current schedule (may not exist in the DB yet).
    pub next_scheduled_date: Option<NaiveDate>,
    pub current: Option<Occurrence>,
    /// Most recent occurrences first, first page only (use `query_library` with taskId for more).
    pub history: Vec<Occurrence>,
    pub history_total: u64,
    pub events: Vec<ActivityEvent>,
}

// ---------------------------------------------------------------- statistics

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RangePreset {
    Today,
    Yesterday,
    Last7Days,
    Last30Days,
    CurrentWeek,
    CurrentMonth,
    CurrentYear,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StatsRange {
    pub preset: RangePreset,
    /// Inclusive, required for `Custom`.
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DayStat {
    pub date: NaiveDate,
    pub scheduled: u32,
    pub completed: u32,
    pub completed_late: u32,
    pub missed: u32,
    pub skipped: u32,
    pub delayed: u32,
    pub pending: u32,
    /// completed / eligible * 100, None when nothing was scheduled.
    pub rate: Option<f64>,
    /// Period not closed yet.
    pub provisional: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WeekStat {
    pub week_start: NaiveDate,
    pub scheduled: u32,
    pub completed: u32,
    pub rate: Option<f64>,
    pub provisional: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CategoryStat {
    pub category_id: Option<Id>,
    pub name: String,
    pub scheduled: u32,
    pub completed: u32,
    pub rate: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CountByDay {
    pub date: NaiveDate,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct OverviewStats {
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// Eligible scheduled occurrences (excludes cancelled; includes provisional pending).
    pub scheduled: u32,
    pub completed: u32,
    pub completed_on_time: u32,
    pub completed_late: u32,
    pub missed: u32,
    pub skipped: u32,
    /// Occurrences with at least one delay event.
    pub delayed: u32,
    pub delay_events: u32,
    /// Pending occurrences currently past their effective deadline (not range-bound).
    pub overdue_now: u32,
    /// Pending occurrences whose period has not closed yet.
    pub pending: u32,
    pub completion_rate: Option<f64>,
    pub provisional: bool,
    pub current_streak: u32,
    pub longest_streak: u32,
    pub daily: Vec<DayStat>,
    pub weekly: Vec<WeekStat>,
    pub categories: Vec<CategoryStat>,
    /// Completions by actual completion day (activity, not scheduled performance).
    pub activity: Vec<CountByDay>,
    pub recent_events: Vec<ActivityEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Heatmap {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub days: Vec<DayStat>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CalendarMonth {
    pub year: i32,
    pub month: u32,
    pub today: NaiveDate,
    pub days: Vec<DayStat>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DayDetail {
    pub date: NaiveDate,
    pub stat: DayStat,
    pub occurrences: Vec<Occurrence>,
    pub completed_that_day: Vec<Occurrence>,
    /// Schedule commitments running on this calendar date (incl. an overnight one from the day before).
    pub commitments: Vec<ScheduleBlock>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TodayProgress {
    pub productivity_date: NaiveDate,
    pub completed: u32,
    pub total: u32,
}

// ---------------------------------------------------------------- settings

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct GeneralSettings {
    pub launch_on_startup: bool,
    pub start_with_widget_visible: bool,
    pub minimise_to_tray: bool,
    /// 0 = Monday ... 6 = Sunday.
    pub week_start: u8,
    /// "HH:MM"
    pub daily_reset_time: String,
    pub time_format: TimeFormat,
    pub date_format: DateFormat,
    pub tray_click: TrayClick,
    pub close_action: CloseAction,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct AppearanceSettings {
    pub theme: ThemeMode,
    /// Colour of the main sticky and the default for new notes. Older settings stored this as
    /// `widgetColor` with its own names; the aliases on `NoteColor` read those.
    #[serde(alias = "widgetColor")]
    pub note_color: NoteColor,
    pub note_style: NoteStyle,
    pub high_contrast: ContrastMode,
    pub font_size: FontSize,
    /// 0.35..=1.0 background opacity.
    pub widget_opacity: f64,
    pub compact: bool,
    pub show_completed: bool,
    pub show_progress: bool,
    pub animations: bool,
    pub lcd_tint: LcdTint,
    pub pixel_texture: PixelTexture,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct WidgetSettings {
    pub visible: bool,
    pub locked: bool,
    pub remember_dimensions: bool,
    pub show_section_headings: bool,
    pub collapse_empty_sections: bool,
    pub desktop_mode: DesktopMode,
    pub collapsed_sections: Vec<Section>,
    /// Tab the widget shows when it opens.
    pub opens_on: Section,
    pub size: WidgetSize,
    /// The task section of the sticky is expanded.
    pub tasks_open: bool,
    /// Note holding the sticky's free text; assigned by the store when it is first saved.
    pub note_id: Option<Id>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct TaskSettings {
    pub default_section: Section,
    pub default_priority: Priority,
    pub default_recurring: bool,
    pub missed_behavior: MissedBehavior,
    pub completed_ordering: CompletedOrdering,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct NotificationSettings {
    pub enabled: bool,
    pub task_reminders: bool,
    pub deadline_reminders: bool,
    pub deadline_lead_minutes: u32,
    pub overdue_reminders: bool,
    pub daily_summary: bool,
    pub daily_summary_time: String,
    pub quiet_hours: bool,
    pub quiet_start: String,
    pub quiet_end: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct ShortcutSettings {
    /// Accelerator strings like "Ctrl+Alt+N"; None = disabled.
    pub quick_add: Option<String>,
    pub open_master: Option<String>,
    pub toggle_widget: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct DataSettings {
    pub auto_backup: bool,
    /// Number of automatic daily backups kept (1..=90).
    pub backup_retention: u32,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct Settings {
    pub general: GeneralSettings,
    pub appearance: AppearanceSettings,
    pub widget: WidgetSettings,
    pub tasks: TaskSettings,
    pub notifications: NotificationSettings,
    pub shortcuts: ShortcutSettings,
    pub data: DataSettings,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            launch_on_startup: false,
            start_with_widget_visible: true,
            minimise_to_tray: true,
            week_start: 0,
            daily_reset_time: "00:00".into(),
            time_format: TimeFormat::System,
            date_format: DateFormat::System,
            tray_click: TrayClick::Dashboard,
            close_action: CloseAction::HideToTray,
        }
    }
}
impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Light,
            note_color: NoteColor::Yellow,
            note_style: NoteStyle::Dark,
            high_contrast: ContrastMode::System,
            font_size: FontSize::Medium,
            widget_opacity: 1.0,
            compact: false,
            show_completed: true,
            show_progress: true,
            animations: true,
            lcd_tint: LcdTint::Sage,
            pixel_texture: PixelTexture::Subtle,
        }
    }
}
impl Default for WidgetSettings {
    fn default() -> Self {
        Self {
            visible: true,
            locked: false,
            remember_dimensions: true,
            show_section_headings: true,
            collapse_empty_sections: false,
            desktop_mode: DesktopMode::Desktop,
            collapsed_sections: vec![],
            opens_on: Section::Daily,
            size: WidgetSize::Medium,
            tasks_open: true,
            note_id: None,
        }
    }
}
impl Default for TaskSettings {
    fn default() -> Self {
        Self {
            default_section: Section::Daily,
            default_priority: Priority::Normal,
            default_recurring: true,
            missed_behavior: MissedBehavior::MarkMissed,
            completed_ordering: CompletedOrdering::InPlace,
        }
    }
}
impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            task_reminders: true,
            deadline_reminders: true,
            deadline_lead_minutes: 15,
            overdue_reminders: false,
            daily_summary: false,
            daily_summary_time: "08:00".into(),
            quiet_hours: false,
            quiet_start: "22:00".into(),
            quiet_end: "07:00".into(),
        }
    }
}
impl Default for ShortcutSettings {
    fn default() -> Self {
        Self {
            quick_add: Some("Ctrl+Alt+N".into()),
            open_master: Some("Ctrl+Alt+S".into()),
            toggle_widget: Some("Ctrl+Alt+W".into()),
        }
    }
}
impl Default for DataSettings {
    fn default() -> Self {
        Self {
            auto_backup: true,
            backup_retention: 7,
        }
    }
}

// ---------------------------------------------------------------- data ownership

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BackupInfo {
    pub file_name: String,
    pub path: String,
    pub kind: BackupKind,
    pub created_utc: DateTime<Utc>,
    pub size_bytes: u64,
    pub schema_version: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportReport {
    pub tasks_added: u32,
    pub tasks_skipped: u32,
    pub occurrences_added: u32,
    pub events_added: u32,
    pub categories_added: u32,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExportResult {
    pub path: String,
    pub bytes: u64,
    pub rows: u64,
}

// ---------------------------------------------------------------- desktop shell

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ShortcutStatus {
    pub action: ShortcutAction,
    pub accelerator: Option<String>,
    pub registered: bool,
    /// Human-readable explanation when registration failed or is unsupported.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlatformInfo {
    pub os: String,
    /// "windows", "x11", "wayland" or "unknown".
    pub session_type: String,
    pub desktop_environment: Option<String>,
    pub tray_available: bool,
    pub global_shortcuts_supported: bool,
    /// What the widget's desktop mode actually achieved, e.g. "desktop-layer", "keep-below", "normal-window".
    pub widget_layer_effective: String,
    /// Honest notes about limitations on this platform.
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AppInfo {
    pub version: String,
    pub build_profile: String,
    pub target: String,
    pub data_dir: String,
    pub backup_dir: String,
    pub db_path: String,
    pub schema_version: i64,
    /// Set when the database could not be opened; the app runs in recovery mode.
    pub db_error: Option<ErrorPayloadRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ErrorPayloadRef {
    pub code: String,
    pub message: String,
}

/// Payload of the `slate://changed` event broadcast to every window after any mutation.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChangeEvent {
    /// Monotonic counter; windows can ignore stale events.
    pub revision: u64,
    /// What changed: "tasks", "occurrences", "settings", "categories", "data" (restore/import), "day" (rollover).
    pub scopes: Vec<String>,
}

// ---------------------------------------------------------------- personal schedule

str_enum!(
    /// Colour of a schedule event (shift, class, ...). `slate` is the neutral default.
    EventColor { Slate = "slate", Pink = "pink", Blue = "blue", Green = "green", Yellow = "yellow", Purple = "purple", Orange = "orange" }
);

#[allow(clippy::derivable_impls)] // the enum comes from `str_enum!`, which has no derive slot
impl Default for EventColor {
    fn default() -> Self {
        Self::Slate
    }
}

/// One block of time in a template (weekday-based). Times "HH:MM"; end <= start = past midnight.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BlockInput {
    /// 0 = Monday ... 6 = Sunday.
    pub weekday: u8,
    pub start: String,
    pub end: String,
    pub label: String,
    #[serde(default)]
    pub color: EventColor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TemplateBlock {
    pub id: Id,
    pub weekday: u8,
    pub start: String,
    pub end: String,
    pub label: String,
    #[serde(default)]
    pub color: EventColor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ScheduleTemplate {
    pub id: Id,
    pub name: String,
    /// Used for every week that has not been customised.
    pub is_default: bool,
    pub blocks: Vec<TemplateBlock>,
}

/// A concrete commitment on a date (from a customised week, the default template or a
/// one-off dated event).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ScheduleBlock {
    /// Row id for customised weeks; None when it comes from the default template or an event.
    pub id: Option<Id>,
    /// Set for a one-off event on a specific date. Such blocks are not part of the weekly
    /// schedule: editing the week or saving it as a template leaves them out.
    #[serde(default)]
    pub event_id: Option<Id>,
    pub date: NaiveDate,
    pub weekday: u8,
    pub start: String,
    pub end: String,
    pub label: String,
    #[serde(default)]
    pub color: EventColor,
    /// Absolute instants (resolved in the local zone; end on the next day for overnight blocks).
    pub start_utc: DateTime<Utc>,
    pub end_utc: DateTime<Utc>,
}

str_enum!(
    /// Where the week's blocks come from.
    WeekSource { Default = "default", Template = "template", Custom = "custom", Empty = "empty" }
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WeekSchedule {
    /// ISO Monday of the week.
    pub week_monday: NaiveDate,
    pub source: WeekSource,
    /// Template the week was copied from (or the default template), if any.
    pub template_id: Option<Id>,
    pub template_name: Option<String>,
    pub blocks: Vec<ScheduleBlock>,
}

str_enum!(
    /// overlaps: the deadline falls inside a commitment.
    /// tight: a commitment takes up part of the hour before the deadline.
    /// same_day: a commitment on the due day (informational, for date-only deadlines too).
    ConflictKind { Overlaps = "overlaps", Tight = "tight", SameDay = "same_day" }
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Conflict {
    pub kind: ConflictKind,
    pub block: ScheduleBlock,
    /// Ready-to-show sentence, e.g. "Due 08:00 Fri during Work (07:00-15:00)". Contains no task text.
    pub message: String,
}

/// Week view for the master Schedule page: commitments + task deadlines in that week.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WeekAgenda {
    pub schedule: WeekSchedule,
    /// Pending occurrences whose effective deadline falls in the week (with conflicts filled).
    pub deadlines: Vec<Occurrence>,
    /// Pending one-off tasks due after this week (long-range), soonest first, max 20.
    pub later: Vec<Occurrence>,
}

// ---------------------------------------------------------------- sticky notes

str_enum!(
    /// Accent colour of a sticky note's title bar. The aliases are the names the widget colour
    /// setting used before it shared this palette.
    NoteColor {
        #[serde(alias = "warm_white")] Purple = "purple",
        #[serde(alias = "classic_yellow")] Yellow = "yellow",
        #[serde(alias = "soft_sage")] Green = "green",
        #[serde(alias = "soft_pink")] Pink = "pink",
        #[serde(alias = "dusty_blue")] Blue = "blue",
        #[serde(alias = "graphite")] Grey = "grey",
    }
);

/// A free-form sticky note. Each open note is its own window labelled `note-<id>`; its
/// position/size is stored in `window_positions` under that label.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Note {
    pub id: Id,
    /// First non-empty line of `content_text` (max 80 chars), "" for an empty note.
    pub title: String,
    /// Sanitised HTML subset (see docs/NOTES.md). Never contains scripts, styles, links or images.
    pub content_html: String,
    /// Plain text used for search and previews.
    pub content_text: String,
    pub color: NoteColor,
    pub always_on_top: bool,
    /// The note's task section is expanded.
    pub tasks_open: bool,
    /// Window currently shown on the desktop. Closing a note sets this false; content is kept.
    pub open: bool,
    pub archived: bool,
    pub created_at: String,
    pub updated_at: String,
    pub archived_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct NoteQuery {
    /// Case-insensitive substring match on content text.
    pub search: Option<String>,
    /// false = active notes, true = archive.
    pub archived: bool,
}
