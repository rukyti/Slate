//! Versioned, transactional migrations. `PRAGMA user_version` is the source of truth; the
//! `schema_migrations` table keeps a human-readable audit trail. Each migration runs inside
//! one transaction, so a failed migration leaves the previous schema intact.
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};

use crate::error::{CoreError, CoreResult};
use crate::time::fmt_utc;

pub struct Migration {
    pub version: i64,
    pub name: &'static str,
    pub sql: &'static str,
}

pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "initial",
        sql: include_str!("../../migrations/0001_initial.sql"),
    },
    Migration {
        version: 2,
        name: "schedule",
        sql: include_str!("../../migrations/0002_schedule.sql"),
    },
    Migration {
        version: 3,
        name: "notes",
        sql: include_str!("../../migrations/0003_notes.sql"),
    },
    Migration {
        version: 4,
        name: "event_colors",
        sql: include_str!("../../migrations/0004_event_colors.sql"),
    },
    Migration {
        version: 5,
        name: "schedule_events",
        sql: include_str!("../../migrations/0005_schedule_events.sql"),
    },
    Migration {
        version: 6,
        name: "note_tasks",
        sql: include_str!("../../migrations/0006_note_tasks.sql"),
    },
    Migration {
        version: 7,
        name: "occ_resolved_index",
        sql: include_str!("../../migrations/0007_occ_resolved_index.sql"),
    },
];

pub const CURRENT_SCHEMA_VERSION: i64 = 7;

pub(crate) fn run(conn: &mut Connection, now: DateTime<Utc>) -> CoreResult<()> {
    conn.execute_batch("CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_utc TEXT NOT NULL);")?;
    let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if current > CURRENT_SCHEMA_VERSION {
        return Err(CoreError::Unavailable(format!(
            "database schema v{current} is newer than this version of Slate supports (v{CURRENT_SCHEMA_VERSION}); update Slate")));
    }
    for m in MIGRATIONS.iter().filter(|m| m.version > current) {
        let tx = conn.transaction()?;
        tx.execute_batch(m.sql)
            .map_err(|e| CoreError::Unavailable(format!("migration {} failed: {e}", m.version)))?;
        tx.execute(
            "INSERT INTO schema_migrations(version, name, applied_utc) VALUES(?1, ?2, ?3)",
            params![m.version, m.name, fmt_utc(now)],
        )?;
        tx.pragma_update(None, "user_version", m.version)?;
        tx.commit()?;
        log::info!("applied migration {} ({})", m.version, m.name);
    }
    Ok(())
}
