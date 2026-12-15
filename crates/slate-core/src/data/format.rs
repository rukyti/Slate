//! JSON export document (format "slate-export", version 1). Shared by export and import.
//! Field names are camelCase; enum values are the same snake_case strings stored in SQLite;
//! instants are RFC 3339 UTC; productivity dates are "YYYY-MM-DD".
use serde::{Deserialize, Serialize};

pub const FORMAT: &str = "slate-export";
pub const VERSION: u32 = 1;

/// Read first to give a clear error for foreign files or future versions.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Header {
    pub format: Option<String>,
    pub version: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Document {
    pub format: String,
    pub version: u32,
    pub exported_utc: String,
    pub app_version: String,
    pub schema_version: i64,
    pub categories: Vec<CategoryDoc>,
    pub tasks: Vec<TaskDoc>,
    /// Personal schedule (added in Slate's schema v2; absent in older exports).
    #[serde(default)]
    pub schedule: Option<ScheduleDoc>,
    /// Sticky notes (added in Slate's schema v3; absent in older exports).
    #[serde(default)]
    pub notes: Option<Vec<NoteDoc>>,
    /// Exported for reference only; never imported.
    #[serde(default)]
    pub settings: serde_json::Value,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CategoryDoc {
    pub name: String,
    pub color: Option<String>,
    pub created_utc: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TaskDoc {
    pub uuid: String,
    pub title: String,
    pub notes: String,
    pub section: String,
    /// 0 low, 1 normal, 2 high, 3 urgent.
    pub priority: i64,
    /// Category name (matched case-insensitively on import).
    pub category: Option<String>,
    pub display_order: i64,
    pub archived_utc: Option<String>,
    pub created_utc: String,
    pub updated_utc: String,
    pub revisions: Vec<RevisionDoc>,
    pub occurrences: Vec<OccurrenceDoc>,
    /// Task-level activity events (not tied to an occurrence: created, edited, archived...).
    #[serde(default)]
    pub events: Vec<EventDoc>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RevisionDoc {
    /// Unique per task; occurrences refer to their revision by this date.
    pub effective_from: String,
    pub active: bool,
    pub frequency: String,
    pub recurring: bool,
    pub weekdays: i64,
    pub month_day: Option<i64>,
    pub last_day_of_month: bool,
    pub start_date: String,
    pub due_date: Option<String>,
    pub due_time: Option<String>,
    pub reminder_time: Option<String>,
    pub title_snapshot: String,
    pub created_utc: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OccurrenceDoc {
    pub uuid: String,
    pub revision_effective_from: Option<String>,
    pub title_snapshot: String,
    pub section: String,
    pub frequency: String,
    pub period_start: String,
    pub period_end: String,
    pub scheduled_date: String,
    pub timezone: String,
    pub original_deadline_utc: String,
    pub effective_deadline_utc: String,
    pub actionable_until_utc: String,
    pub deadline_day: String,
    pub outcome: String,
    pub completed_utc: Option<String>,
    pub completed_day: Option<String>,
    pub completed_late: bool,
    pub skipped_utc: Option<String>,
    pub skip_reason: Option<String>,
    pub delay_count: i64,
    pub resolved_utc: Option<String>,
    pub reminder_utc: Option<String>,
    pub created_utc: String,
    pub events: Vec<EventDoc>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EventDoc {
    pub kind: String,
    pub at_utc: String,
    pub payload: serde_json::Value,
}

/// Personal schedule: templates (merged by name on import), customised weeks (imported
/// only for weeks that are not customised already) and one-off dated events (skipped when an
/// identical event exists).
#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScheduleDoc {
    pub templates: Vec<TemplateDoc>,
    pub weeks: Vec<WeekDoc>,
    /// Added in Slate's schema v5; absent in older exports.
    #[serde(default)]
    pub events: Vec<ScheduleEventDoc>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TemplateDoc {
    pub name: String,
    pub is_default: bool,
    pub blocks: Vec<TemplateBlockDoc>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TemplateBlockDoc {
    /// 0 = Monday ... 6 = Sunday.
    pub weekday: i64,
    /// "HH:MM" local; end <= start = past midnight.
    pub start: String,
    pub end: String,
    pub label: String,
    /// Event colour (absent in older exports = default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WeekDoc {
    /// ISO Monday of the week.
    pub week_monday: String,
    /// Name of the template the week was copied from (None = edited by hand).
    pub template: Option<String>,
    pub blocks: Vec<WeekBlockDoc>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WeekBlockDoc {
    /// Calendar date the block starts on (inside the week).
    pub date: String,
    pub start: String,
    pub end: String,
    pub label: String,
    /// Event colour (absent in older exports = default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScheduleEventDoc {
    /// Calendar date the event starts on.
    pub date: String,
    pub start: String,
    pub end: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

/// A sticky note. Imported closed; a note whose `createdUtc` and `contentHtml` match an
/// existing note is skipped. Window geometry is not exported.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoteDoc {
    /// Sanitised HTML subset (re-sanitised on import).
    pub content_html: String,
    pub color: String,
    pub always_on_top: bool,
    pub archived_utc: Option<String>,
    pub created_utc: String,
    pub updated_utc: String,
}
