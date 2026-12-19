//! Backups: transactionally consistent snapshots made with `VACUUM INTO`, written to a
//! temporary file, fsynced and atomically renamed. The live database file is never copied.
use std::path::{Path, PathBuf};

use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use rusqlite::{Connection, OpenFlags};

use super::fsutil::{sync_dir, sync_file, TempGuard};
use crate::db::{Store, CURRENT_SCHEMA_VERSION};
use crate::error::{CoreError, CoreResult};
use crate::models::{BackupInfo, BackupKind};
use crate::time::{fmt_utc, parse_utc};

const PREFIX: &str = "slate-";
const EXT: &str = ".sqlite3";
/// Safety backups (made before restore/import) kept at least; older ones are pruned automatically.
pub(crate) const SAFETY_RETENTION: usize = 5;
/// Safety backups younger than this are never pruned, however many imports ran.
pub(crate) const SAFETY_MIN_DAYS: i64 = 14;
/// Tables every Slate database has; a file lacking any of them is not a Slate backup.
const REQUIRED_TABLES: &[&str] = &[
    "categories",
    "tasks",
    "schedule_revisions",
    "occurrences",
    "activity_events",
    "settings",
    "meta",
];

const META_LAST_CHANGE: &str = "last_data_change_utc";
const META_LAST_AUTO: &str = "last_auto_backup_utc";
const META_LAST_AUTO_DAY: &str = "last_auto_backup_day";

/// Parsed backup file name: `slate-{kind}-YYYYMMDD-HHMMSS[-N].sqlite3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BackupName {
    pub kind: BackupKind,
    pub created: DateTime<Utc>,
    pub seq: u32,
}

pub(crate) fn parse_name(name: &str) -> Option<BackupName> {
    let stem = name.strip_prefix(PREFIX)?.strip_suffix(EXT)?;
    let (kind_s, rest) = stem.split_once('-')?;
    let kind = BackupKind::parse(kind_s)?;
    if rest.len() < 15 {
        return None;
    }
    let (stamp, tail) = rest.split_at(15);
    let naive = NaiveDateTime::parse_from_str(stamp, "%Y%m%d-%H%M%S").ok()?;
    let seq = match tail {
        "" => 1,
        t => {
            let n: u32 = t.strip_prefix('-')?.parse().ok()?;
            if n < 2 {
                return None;
            }
            n
        }
    };
    Some(BackupName {
        kind,
        created: Utc.from_utc_datetime(&naive),
        seq,
    })
}

pub(crate) fn file_name_for(kind: BackupKind, at: DateTime<Utc>, seq: u32) -> String {
    let stamp = at.format("%Y%m%d-%H%M%S");
    if seq <= 1 {
        format!("{PREFIX}{kind}-{stamp}{EXT}")
    } else {
        format!("{PREFIX}{kind}-{stamp}-{seq}{EXT}")
    }
}

fn open_read_only(path: &Path) -> rusqlite::Result<Connection> {
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
}

fn read_schema_version(path: &Path) -> Option<i64> {
    open_read_only(path)
        .ok()?
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .ok()
}

fn info_for(
    path: &Path,
    name: Option<BackupName>,
    schema_version: Option<i64>,
) -> CoreResult<BackupInfo> {
    let meta = std::fs::metadata(path)?;
    let created = match name {
        Some(n) => n.created,
        None => meta
            .modified()
            .map(DateTime::<Utc>::from)
            .unwrap_or_else(|_| Utc::now()),
    };
    Ok(BackupInfo {
        file_name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path: path.to_string_lossy().into_owned(),
        kind: name.map(|n| n.kind).unwrap_or(BackupKind::Manual),
        created_utc: created,
        size_bytes: meta.len(),
        schema_version,
    })
}

/// Backups in `dir` (files matching the naming scheme), newest first. A missing directory
/// is an empty list. Unreadable files are still listed with `schema_version: None`.
pub fn list_backups(dir: &Path) -> CoreResult<Vec<BackupInfo>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut found: Vec<(BackupName, BackupInfo)> = Vec::new();
    for entry in entries {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().and_then(parse_name) else {
            continue;
        };
        let path = entry.path();
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let info = match info_for(&path, Some(name), read_schema_version(&path)) {
            Ok(i) => i,
            Err(e) => {
                log::warn!("skipping unreadable backup entry: {e}");
                continue;
            }
        };
        found.push((name, info));
    }
    found.sort_by(|a, b| {
        (b.0.created, b.0.seq, b.1.file_name.as_str()).cmp(&(
            a.0.created,
            a.0.seq,
            a.1.file_name.as_str(),
        ))
    });
    Ok(found.into_iter().map(|(_, i)| i).collect())
}

/// Validate a backup without modifying it: SQLite integrity check, schema version in
/// 1..=CURRENT_SCHEMA_VERSION, required tables present.
pub fn inspect_backup(path: &Path) -> CoreResult<BackupInfo> {
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() {
        return Err(CoreError::Format("backup path is not a file".into()));
    }
    if meta.len() == 0 {
        return Err(CoreError::Format("backup file is empty".into()));
    }
    let not_db =
        |e: rusqlite::Error| CoreError::Format(format!("not a readable SQLite database: {e}"));
    let conn = open_read_only(path).map_err(not_db)?;
    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(not_db)?;
    if integrity != "ok" {
        return Err(CoreError::Format(format!(
            "backup failed the integrity check: {integrity}"
        )));
    }
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(not_db)?;
    if version > CURRENT_SCHEMA_VERSION {
        return Err(CoreError::Unavailable(format!(
            "backup uses schema v{version}, newer than this version of Slate supports (v{CURRENT_SCHEMA_VERSION}); update Slate first")));
    }
    if version < 1 {
        return Err(CoreError::Format(
            "file is not a Slate database (no schema version)".into(),
        ));
    }
    for table in REQUIRED_TABLES {
        let n: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |r| r.get(0),
            )
            .map_err(not_db)?;
        if n == 0 {
            return Err(CoreError::Format(format!(
                "file is not a Slate database (missing table {table})"
            )));
        }
    }
    drop(conn);
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(parse_name);
    info_for(path, name, Some(version))
}

/// Pick a file name in `dir` that does not exist yet (adds `-2`, `-3`... within one second).
fn unique_target(dir: &Path, kind: BackupKind, at: DateTime<Utc>) -> CoreResult<PathBuf> {
    for seq in 1..10_000 {
        let p = dir.join(file_name_for(kind, at, seq));
        if !p.exists() {
            return Ok(p);
        }
    }
    Err(CoreError::Conflict(
        "too many backups with the same timestamp".into(),
    ))
}

impl Store {
    pub(crate) fn backup_impl(&self, dir: &Path, kind: BackupKind) -> CoreResult<BackupInfo> {
        std::fs::create_dir_all(dir)?;
        let now = self.now();
        let tmp = TempGuard::new(dir.join(format!(
            ".slate-backup-{}.tmp",
            uuid::Uuid::new_v4().simple()
        )));
        // VACUUM INTO produces a consistent, compacted snapshot of the committed state
        // (it runs inside a read transaction) without touching the live file.
        let target_str = tmp
            .path()
            .to_str()
            .ok_or_else(|| CoreError::invalid("backup directory path is not valid UTF-8"))?;
        self.conn.execute("VACUUM INTO ?1", [target_str])?;
        {
            // Make the snapshot a self-contained rollback-journal database (no -wal/-shm sidecars).
            let c = Connection::open_with_flags(
                tmp.path(),
                OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            c.query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(()))?;
        }
        sync_file(tmp.path())?;
        let mut tmp = tmp;
        let target = unique_target(dir, kind, now)?;
        std::fs::rename(tmp.path(), &target)?;
        tmp.disarm();
        sync_dir(dir);
        let name = target
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(parse_name);
        let info = info_for(&target, name, Some(self.schema_version()?))?;
        if kind == BackupKind::Safety {
            let since = now - chrono::Duration::days(SAFETY_MIN_DAYS);
            prune(dir, BackupKind::Safety, SAFETY_RETENTION, Some(since));
        }
        log::info!("{kind} backup written ({} bytes)", info.size_bytes);
        Ok(info)
    }

    pub(crate) fn auto_backup_impl(&self, dir: &Path) -> CoreResult<Option<BackupInfo>> {
        let settings = self.settings().data.clone();
        if !settings.auto_backup {
            return Ok(None);
        }
        let Some(last_change) = self
            .meta_get(META_LAST_CHANGE)?
            .and_then(|s| parse_utc(&s).ok())
        else {
            return Ok(None);
        };
        let last_auto = self
            .meta_get(META_LAST_AUTO)?
            .and_then(|s| parse_utc(&s).ok());
        // Strictly older: a change in the same second as the last backup may not be in it.
        if matches!(last_auto, Some(t) if last_change < t) {
            return Ok(None);
        }
        let now = self.now();
        let today = crate::time::fmt_date(self.ctx().date_of(now));
        if self.meta_get(META_LAST_AUTO_DAY)?.as_deref() == Some(today.as_str()) {
            return Ok(None);
        }
        let info = self.backup_impl(dir, BackupKind::Auto)?;
        self.meta_set(META_LAST_AUTO, &fmt_utc(now))?;
        self.meta_set(META_LAST_AUTO_DAY, &today)?;
        prune(
            dir,
            BackupKind::Auto,
            settings.backup_retention.clamp(1, 90) as usize,
            None,
        );
        Ok(Some(info))
    }
}

/// Delete all but the newest `keep` backups of `kind`, sparing any made at or after `since`.
/// Never touches other kinds. Failures are logged, not fatal: a backup that could not be pruned is still a backup.
pub(crate) fn prune(dir: &Path, kind: BackupKind, keep: usize, since: Option<DateTime<Utc>>) {
    let list = match list_backups(dir) {
        Ok(l) => l,
        Err(e) => {
            log::warn!("backup retention skipped: {e}");
            return;
        }
    };
    let old = list.into_iter().filter(|b| b.kind == kind).skip(keep);
    for old in old.filter(|b| !matches!(since, Some(t) if b.created_utc >= t)) {
        if let Err(e) = std::fs::remove_file(&old.path) {
            log::warn!("could not prune old backup: {e}");
        }
    }
}
