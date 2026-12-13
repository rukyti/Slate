//! SQLite store: connection setup, migrations, integrity checks and small shared helpers.
//!
//! `Store` is the single authoritative owner of persistent state. Functionality is split
//! across modules as separate `impl Store` blocks:
//!   - `engine::*`   task definitions, schedule revisions, occurrence generation, actions, widget view
//!   - `queries::*`  statistics, library, calendar, task detail
//!   - `data::*`     backups, restore, JSON/CSV export, JSON import
//!   - `schedule::*` personal weekly schedule and deadline conflicts
//!   - `notes::*`    free-form sticky notes
mod migrations;

pub use migrations::{CURRENT_SCHEMA_VERSION, MIGRATIONS};

use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};

use crate::error::{CoreError, CoreResult};
use crate::models::{Category, Id, Settings};
use crate::time::{fmt_utc, Clock, DayContext, SystemClock};

/// File name of the live database inside the data directory.
pub const DB_FILE_NAME: &str = "slate.sqlite3";

pub struct Store {
    pub(crate) conn: Connection,
    pub(crate) clock: Arc<dyn Clock>,
    /// None for in-memory test databases.
    pub(crate) path: Option<PathBuf>,
    settings: Settings,
    /// Fixed timezone instead of the system zone (tests, diagnostics).
    tz_override: Option<chrono_tz::Tz>,
}

impl Store {
    /// Open (or create) the database at `path`. Refuses to touch a file that fails an
    /// integrity check: the caller must enter recovery mode instead of recreating it.
    pub fn open(path: &Path) -> CoreResult<Self> {
        Self::open_with_clock(path, Arc::new(SystemClock))
    }

    pub fn open_with_clock(path: &Path, clock: Arc<dyn Clock>) -> CoreResult<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let existed = path.exists()
            && std::fs::metadata(path)
                .map(|m| m.len() > 0)
                .unwrap_or(false);
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        configure(&conn, true)?;
        if existed {
            quick_check(&conn)?;
        }
        let mut store = Self {
            conn,
            clock,
            path: Some(path.to_path_buf()),
            settings: Settings::default(),
            tz_override: None,
        };
        store.migrate()?;
        store.settings = store.load_settings()?;
        Ok(store)
    }

    /// In-memory database for tests.
    pub fn open_in_memory(clock: Arc<dyn Clock>) -> CoreResult<Self> {
        let conn = Connection::open_in_memory()?;
        configure(&conn, false)?;
        let mut store = Self {
            conn,
            clock,
            path: None,
            settings: Settings::default(),
            tz_override: None,
        };
        store.migrate()?;
        store.settings = store.load_settings()?;
        Ok(store)
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
    pub fn now(&self) -> DateTime<Utc> {
        self.clock.now()
    }
    pub fn clock(&self) -> Arc<dyn Clock> {
        self.clock.clone()
    }
    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    /// Calendar context from current settings and the *current* system timezone
    /// (re-evaluated on every call so timezone changes are picked up).
    pub fn ctx(&self) -> DayContext {
        let mut c = DayContext::from_settings(&self.settings);
        if let Some(tz) = self.tz_override {
            c.tz = tz;
        }
        c
    }

    /// Use a fixed IANA zone instead of the system zone (None = follow the system again).
    /// Intended for tests and diagnostics; the app itself always follows the system zone.
    pub fn set_timezone_override(&mut self, tz: Option<chrono_tz::Tz>) {
        self.tz_override = tz;
    }

    pub fn schema_version(&self) -> CoreResult<i64> {
        Ok(self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }

    fn migrate(&mut self) -> CoreResult<()> {
        migrations::run(&mut self.conn, self.clock.now())
    }

    /// Reload after the underlying data was replaced (restore/import).
    pub fn reload(&mut self) -> CoreResult<()> {
        self.migrate()?;
        self.settings = self.load_settings()?;
        Ok(())
    }

    // ------------------------------------------------------------ meta

    pub fn meta_get(&self, key: &str) -> CoreResult<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn meta_set(&self, key: &str, value: &str) -> CoreResult<()> {
        self.conn.execute("INSERT INTO meta(key, value) VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![key, value])?;
        Ok(())
    }

    /// Record that user data changed (drives "backup once per day when data changed").
    pub fn mark_data_changed(&self) -> CoreResult<()> {
        self.meta_set("last_data_change_utc", &fmt_utc(self.now()))
    }

    // ------------------------------------------------------------ settings

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    fn load_settings(&self) -> CoreResult<Settings> {
        let raw: Option<String> = self
            .conn
            .query_row("SELECT value FROM settings WHERE key = 'app'", [], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(match raw {
            // Unknown/missing fields fall back to defaults (serde(default)), so older files keep working.
            Some(s) => serde_json::from_str(&s).unwrap_or_else(|e| {
                log::warn!("settings unreadable, using defaults: {e}");
                Settings::default()
            }),
            None => Settings::default(),
        })
    }

    /// Validate and persist settings. Returns the normalised settings.
    pub fn save_settings(&mut self, s: Settings) -> CoreResult<Settings> {
        let s = crate::settings::validate(s)?;
        let json = serde_json::to_string(&s)?;
        self.conn.execute("INSERT INTO settings(key, value) VALUES('app', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value", [json])?;
        self.settings = s.clone();
        Ok(s)
    }

    // ------------------------------------------------------------ window positions

    pub fn window_position(&self, label: &str) -> CoreResult<Option<WindowPosition>> {
        Ok(self.conn.query_row(
            "SELECT x, y, width, height, monitor_name, scale_factor FROM window_positions WHERE label = ?1", [label],
            |r| Ok(WindowPosition { x: r.get(0)?, y: r.get(1)?, width: r.get(2)?, height: r.get(3)?, monitor_name: r.get(4)?, scale_factor: r.get(5)? }),
        ).optional()?)
    }

    pub fn save_window_position(&self, label: &str, p: &WindowPosition) -> CoreResult<()> {
        self.conn.execute(
            "INSERT INTO window_positions(label, x, y, width, height, monitor_name, scale_factor, updated_utc)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(label) DO UPDATE SET x=excluded.x, y=excluded.y, width=excluded.width, height=excluded.height,
               monitor_name=excluded.monitor_name, scale_factor=excluded.scale_factor, updated_utc=excluded.updated_utc",
            params![label, p.x, p.y, p.width, p.height, p.monitor_name, p.scale_factor, fmt_utc(self.now())],
        )?;
        Ok(())
    }

    pub fn clear_window_position(&self, label: &str) -> CoreResult<()> {
        self.conn
            .execute("DELETE FROM window_positions WHERE label = ?1", [label])?;
        Ok(())
    }

    // ------------------------------------------------------------ categories

    pub fn list_categories(&self) -> CoreResult<Vec<Category>> {
        let mut st = self.conn.prepare_cached(
            "SELECT id, name, color FROM categories ORDER BY name COLLATE NOCASE",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Category {
                id: r.get(0)?,
                name: r.get(1)?,
                color: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn create_category(&self, name: &str, color: Option<&str>) -> CoreResult<Category> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err(CoreError::invalid("category name must be 1-60 characters"));
        }
        if let Some(c) = color {
            if !is_hex_color(c) {
                return Err(CoreError::invalid("color must be #RRGGBB"));
            }
        }
        if let Some(existing) = self
            .conn
            .query_row(
                "SELECT id, name, color FROM categories WHERE name = ?1 COLLATE NOCASE",
                [name],
                |r| {
                    Ok(Category {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        color: r.get(2)?,
                    })
                },
            )
            .optional()?
        {
            return Ok(existing);
        }
        self.conn.execute(
            "INSERT INTO categories(name, color, created_utc) VALUES(?1, ?2, ?3)",
            params![name, color, fmt_utc(self.now())],
        )?;
        self.mark_data_changed()?;
        Ok(Category {
            id: self.conn.last_insert_rowid(),
            name: name.into(),
            color: color.map(Into::into),
        })
    }

    pub fn delete_category(&self, id: Id) -> CoreResult<()> {
        self.conn
            .execute("DELETE FROM categories WHERE id = ?1", [id])?;
        self.mark_data_changed()?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowPosition {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub monitor_name: Option<String>,
    pub scale_factor: f64,
}

fn is_hex_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit())
}

/// Connection pragmas. WAL: readers never block the single writer and commits are cheap
/// (one fsync per checkpoint rather than per transaction); `synchronous=NORMAL` is the
/// documented safe pairing with WAL (durable across application crashes; a power loss can
/// lose only the last transactions, never corrupt the file).
pub(crate) fn configure(conn: &Connection, file_backed: bool) -> CoreResult<()> {
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;")?;
    if file_backed {
        conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
        conn.execute_batch("PRAGMA synchronous = NORMAL; PRAGMA wal_autocheckpoint = 256; PRAGMA journal_size_limit = 1048576;")?;
    }
    Ok(())
}

pub(crate) fn quick_check(conn: &Connection) -> CoreResult<()> {
    let res: String = conn
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(|e| CoreError::Unavailable(format!("database unreadable: {e}")))?;
    if res != "ok" {
        return Err(CoreError::Unavailable(format!(
            "integrity check failed: {res}"
        )));
    }
    Ok(())
}
