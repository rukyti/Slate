//! App state: the `Store` plus shell bookkeeping.
//! Hold the store mutex only around store calls. Window/tray/shortcut/dialog APIs wait on the
//! main thread, which may itself be waiting for the store.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use slate_core::models::{BackupInfo, BackupKind, Settings};
use slate_core::{CoreError, ErrorPayload, Store, DB_FILE_NAME};

use crate::platform::{LayerOutcome, SessionInfo};
use crate::scheduler::Scheduler;
use crate::shortcuts::ShortcutRegistry;
use crate::tray::TrayHandles;
use crate::windows::position::PositionSaver;

pub type CmdResult<T> = Result<T, ErrorPayload>;

pub fn payload(code: &str, message: impl Into<String>) -> ErrorPayload {
    ErrorPayload {
        code: code.into(),
        message: message.into(),
    }
}

/// Convert a core error for the frontend and log its code (never its data).
pub fn core_err(e: CoreError) -> ErrorPayload {
    let p = ErrorPayload::from(&e);
    match p.code.as_str() {
        "invalid" | "not_found" | "conflict" => log::debug!("command rejected: {}", p.code),
        // Format errors can quote imported values, so only these messages are logged.
        "database" | "io" | "disk_full" | "permission" => {
            log::warn!("command failed: {}: {}", p.code, p.message)
        }
        _ => log::warn!("command failed: {}", p.code),
    }
    p
}

pub fn invalid(message: impl Into<String>) -> ErrorPayload {
    payload("invalid", message)
}

/// Lock a mutex, recovering from poisoning (a panic while holding the lock). SQLite rolls
/// back any open transaction when its statement/transaction guard is dropped, so the store
/// stays consistent.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub backup_dir: PathBuf,
    pub log_dir: PathBuf,
}

impl AppPaths {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            db_path: data_dir.join(DB_FILE_NAME),
            backup_dir: data_dir.join("backups"),
            log_dir: data_dir.join("logs"),
            data_dir,
        }
    }
}

pub struct AppState {
    pub paths: AppPaths,
    store: Mutex<Option<Store>>,
    db_error: Mutex<Option<ErrorPayload>>,
    revision: AtomicU64,
    pub scheduler: Scheduler,
    pub session: SessionInfo,
    pub tray_available: AtomicBool,
    pub tray: Mutex<Option<TrayHandles>>,
    pub layer: Mutex<LayerOutcome>,
    pub shortcuts: ShortcutRegistry,
    pub positions: PositionSaver,
}

impl AppState {
    /// Open the database. On failure (corrupt file, newer schema, permissions, disk) the app
    /// runs in recovery mode: the file is left untouched and never recreated.
    pub fn new(paths: AppPaths, session: SessionInfo) -> Self {
        let (store, db_error) = match Store::open(&paths.db_path) {
            Ok(s) => (Some(s), None),
            Err(e) => {
                let p = ErrorPayload::from(&e);
                log::error!(
                    "database could not be opened, entering recovery mode: {}: {}",
                    p.code,
                    p.message
                );
                (None, Some(p))
            }
        };
        let mode = store
            .as_ref()
            .map(|s| s.settings().widget.desktop_mode)
            .unwrap_or(slate_core::models::DesktopMode::Desktop);
        let layer: LayerOutcome = crate::platform::expected_outcome(mode, &session);
        if let Err(e) = std::fs::create_dir_all(&paths.backup_dir) {
            log::warn!("cannot create backup directory: {e}");
        }
        Self {
            paths,
            store: Mutex::new(store),
            db_error: Mutex::new(db_error),
            revision: AtomicU64::new(0),
            scheduler: Scheduler::new(),
            session,
            tray_available: AtomicBool::new(false),
            tray: Mutex::new(None),
            layer: Mutex::new(layer),
            shortcuts: ShortcutRegistry::new(),
            positions: PositionSaver::new(),
        }
    }

    pub fn db_error(&self) -> Option<ErrorPayload> {
        lock(&self.db_error).clone()
    }

    pub fn has_store(&self) -> bool {
        lock(&self.store).is_some()
    }

    fn unavailable(&self) -> ErrorPayload {
        let detail = self
            .db_error()
            .map(|e| e.message)
            .unwrap_or_else(|| "unknown error".into());
        payload(
            "unavailable",
            format!("The Slate database could not be opened ({detail}). Your data file was left untouched; restore a backup in Settings > Data."),
        )
    }

    pub fn read<T>(&self, f: impl FnOnce(&Store) -> Result<T, CoreError>) -> CmdResult<T> {
        let guard = lock(&self.store);
        match guard.as_ref() {
            Some(s) => f(s).map_err(core_err),
            None => Err(self.unavailable()),
        }
    }

    pub fn write<T>(&self, f: impl FnOnce(&mut Store) -> Result<T, CoreError>) -> CmdResult<T> {
        let mut guard = lock(&self.store);
        match guard.as_mut() {
            Some(s) => f(s).map_err(core_err),
            None => Err(self.unavailable()),
        }
    }

    /// Run `f` with the store if it is open (used by the scheduler); None in recovery mode.
    pub fn with_store<T>(&self, f: impl FnOnce(&mut Store) -> T) -> Option<T> {
        lock(&self.store).as_mut().map(f)
    }

    /// Current settings, or defaults in recovery mode.
    pub fn settings(&self) -> Settings {
        lock(&self.store)
            .as_ref()
            .map(|s| s.settings().clone())
            .unwrap_or_default()
    }

    pub fn schema_version(&self) -> i64 {
        lock(&self.store)
            .as_ref()
            .and_then(|s| s.schema_version().ok())
            .unwrap_or(0)
    }

    pub fn next_revision(&self) -> u64 {
        self.revision.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn tray_available(&self) -> bool {
        self.tray_available.load(Ordering::SeqCst)
    }

    /// Restore a validated backup file. With an open store this delegates to
    /// `Store::restore_backup` (which validates, makes a safety backup and swaps atomically).
    /// In recovery mode there is no usable store, so the broken file is preserved under a
    /// `.broken-<timestamp>` name (never deleted), the backup is copied into place and the
    /// store is reopened. Returns the safety copy that was made.
    pub fn restore_from(&self, backup: &Path) -> CmdResult<BackupInfo> {
        let mut guard = lock(&self.store);
        if let Some(store) = guard.as_mut() {
            return store
                .restore_backup(backup, &self.paths.backup_dir)
                .map_err(core_err);
        }
        slate_core::data::inspect_backup(backup).map_err(core_err)?;
        let preserved = recovery::replace_database(&self.paths.db_path, backup).map_err(|e| {
            log::error!("recovery restore failed: {e}");
            payload("io", format!("Restoring the backup failed: {e}"))
        })?;
        match Store::open(&self.paths.db_path) {
            Ok(s) => {
                *guard = Some(s);
                *lock(&self.db_error) = None;
                log::info!("recovered database from backup");
                Ok(preserved)
            }
            Err(e) => {
                let p = ErrorPayload::from(&e);
                log::error!("restored backup did not open: {}: {}", p.code, p.message);
                if let Err(undo) = recovery::undo_replace(&self.paths.db_path, &preserved) {
                    log::error!("could not put the original database file back: {undo}");
                }
                Err(p)
            }
        }
    }
}

mod recovery {
    use super::*;
    use std::fs;
    use std::io::Write;

    const SUFFIXES: [&str; 3] = ["", "-wal", "-shm"];

    fn with_suffix(p: &Path, suffix: &str) -> PathBuf {
        let mut s = p.as_os_str().to_os_string();
        s.push(suffix);
        PathBuf::from(s)
    }

    /// Move the unusable database (and its WAL/SHM side files) aside, then copy `backup`
    /// into place via a temporary file + rename so a crash never leaves a half-written DB.
    pub fn replace_database(db: &Path, backup: &Path) -> std::io::Result<BackupInfo> {
        let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
        let preserved = with_suffix(db, &format!(".broken-{stamp}"));
        let mut size = 0;
        for suffix in SUFFIXES {
            let src = with_suffix(db, suffix);
            if src.exists() {
                if suffix.is_empty() {
                    size = fs::metadata(&src).map(|m| m.len()).unwrap_or(0);
                }
                fs::rename(&src, with_suffix(&preserved, suffix))?;
            }
        }
        let tmp = with_suffix(db, ".restore-tmp");
        let result = (|| {
            fs::copy(backup, &tmp)?;
            fs::OpenOptions::new().write(true).open(&tmp)?.flush()?;
            fs::File::open(&tmp)?.sync_all()?;
            fs::rename(&tmp, db)
        })();
        if let Err(e) = result {
            let _ = fs::remove_file(&tmp);
            for suffix in SUFFIXES {
                let moved = with_suffix(&preserved, suffix);
                if moved.exists() {
                    let _ = fs::rename(&moved, with_suffix(db, suffix));
                }
            }
            return Err(e);
        }
        Ok(BackupInfo {
            file_name: preserved
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            path: preserved.to_string_lossy().into_owned(),
            kind: BackupKind::Safety,
            created_utc: chrono::Utc::now(),
            size_bytes: size,
            schema_version: None,
        })
    }

    pub fn undo_replace(db: &Path, preserved: &BackupInfo) -> std::io::Result<()> {
        let preserved = PathBuf::from(&preserved.path);
        for suffix in SUFFIXES {
            let _ = fs::remove_file(with_suffix(db, suffix));
        }
        for suffix in SUFFIXES {
            let moved = with_suffix(&preserved, suffix);
            if moved.exists() {
                fs::rename(&moved, with_suffix(db, suffix))?;
            }
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn replace_preserves_original_and_undo_restores_it() {
            let dir = std::env::temp_dir().join(format!("slate-recovery-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            let db = dir.join("slate.sqlite3");
            fs::write(&db, b"broken").unwrap();
            fs::write(with_suffix(&db, "-wal"), b"wal").unwrap();
            let backup = dir.join("backup.sqlite3");
            fs::write(&backup, b"good").unwrap();

            let info = replace_database(&db, &backup).unwrap();
            assert_eq!(fs::read(&db).unwrap(), b"good");
            assert!(!with_suffix(&db, "-wal").exists());
            assert_eq!(fs::read(&info.path).unwrap(), b"broken");
            assert_eq!(info.size_bytes, 6);

            undo_replace(&db, &info).unwrap();
            assert_eq!(fs::read(&db).unwrap(), b"broken");
            assert_eq!(fs::read(with_suffix(&db, "-wal")).unwrap(), b"wal");
            let _ = fs::remove_dir_all(&dir);
        }
    }
}
