//! Restore: replace the live database contents with a validated backup using SQLite's
//! online backup API. The page copy runs as a single write transaction on the live
//! connection, so if it fails part-way SQLite rolls it back and the live data is untouched.
use std::path::Path;

use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, OpenFlags};

use super::backup::inspect_backup;
use crate::db::{configure, quick_check, Store};
use crate::error::{CoreError, CoreResult};
use crate::models::{BackupInfo, BackupKind};

/// Copy every page of `src` into `dst` in one step (one destination transaction).
/// `fail_after_pages` is a test hook: copy that many pages, then abandon the backup.
pub(crate) fn copy_database(
    src: &Connection,
    dst: &mut Connection,
    fail_after_pages: Option<i32>,
) -> CoreResult<()> {
    let backup = Backup::new(src, dst)?;
    if let Some(n) = fail_after_pages {
        let r = backup.step(n)?;
        // Dropping an unfinished backup calls sqlite3_backup_finish, which rolls back the
        // destination transaction.
        drop(backup);
        return Err(CoreError::Unavailable(format!(
            "restore interrupted (step result {r:?})"
        )));
    }
    match backup.step(-1)? {
        StepResult::Done => Ok(()),
        other => Err(CoreError::Unavailable(format!(
            "restore could not complete ({other:?}); the database is busy"
        ))),
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

impl Store {
    pub(crate) fn restore_impl(
        &mut self,
        path: &Path,
        backup_dir: &Path,
        fail_after_pages: Option<i32>,
    ) -> CoreResult<BackupInfo> {
        if let Some(live) = self.path() {
            if same_file(live, path) {
                return Err(CoreError::invalid(
                    "cannot restore the live database onto itself",
                ));
            }
        }
        inspect_backup(path)?;
        let safety = self.backup_impl(backup_dir, BackupKind::Safety)?;
        let src = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        self.conn.flush_prepared_statement_cache();
        copy_database(&src, &mut self.conn, fail_after_pages)?;
        drop(src);
        if let Err(e) = self.after_replace() {
            // The restored file could not be brought up (e.g. a migration failed): put back
            // the safety copy so the user is left with exactly what they had.
            log::error!("restored database unusable, rolling back to safety backup: {e}");
            let back = Connection::open_with_flags(
                &safety.path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            copy_database(&back, &mut self.conn, None)?;
            self.after_replace()?;
            return Err(e);
        }
        self.mark_data_changed()?;
        log::info!("database restored from backup");
        Ok(safety)
    }

    /// Re-apply connection settings (the copied header carries the source's journal mode),
    /// migrate older schemas, reload settings and verify integrity.
    fn after_replace(&mut self) -> CoreResult<()> {
        self.conn.flush_prepared_statement_cache();
        configure(&self.conn, self.path().is_some())?;
        self.reload()?;
        quick_check(&self.conn)
    }
}
