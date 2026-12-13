//! Backups, restore, export and import (see docs/DATA.md for formats and guarantees).
//!
//! - `backup`: `VACUUM INTO` snapshots, naming, listing, inspection, retention
//! - `restore`: online-backup-API restore with a safety backup first
//! - `export_json` / `import`: versioned JSON document (`format`)
//! - `export_csv`: spreadsheet export with formula-injection protection
//! - `fsutil`: temp-file + fsync + atomic rename helpers
use std::path::Path;

use crate::db::Store;
use crate::error::CoreResult;
use crate::models::*;

mod backup;
mod export_csv;
mod export_json;
pub mod format;
mod fsutil;
mod import;
mod restore;

pub use import::MAX_IMPORT_BYTES;

#[cfg(test)]
mod tests;

/// Backups found in `dir`, newest first.
pub fn list_backups(dir: &Path) -> CoreResult<Vec<BackupInfo>> {
    backup::list_backups(dir)
}
/// Validate a backup file (integrity + schema compatibility) without modifying anything.
pub fn inspect_backup(path: &Path) -> CoreResult<BackupInfo> {
    backup::inspect_backup(path)
}

impl Store {
    pub fn backup_now(&self, dir: &Path, kind: BackupKind) -> CoreResult<BackupInfo> {
        self.backup_impl(dir, kind)
    }
    /// Once per productivity day when data changed since the last backup; applies retention.
    pub fn auto_backup_if_needed(&self, dir: &Path) -> CoreResult<Option<BackupInfo>> {
        self.auto_backup_impl(dir)
    }
    /// Returns the safety backup made before restoring.
    pub fn restore_backup(&mut self, path: &Path, backup_dir: &Path) -> CoreResult<BackupInfo> {
        self.restore_impl(path, backup_dir, None)
    }
    pub fn export_json(&self, path: &Path) -> CoreResult<ExportResult> {
        self.export_json_impl(path)
    }
    pub fn export_csv(&self, path: &Path) -> CoreResult<ExportResult> {
        self.export_csv_impl(path)
    }
    pub fn import_json(&mut self, path: &Path, backup_dir: &Path) -> CoreResult<ImportReport> {
        self.import_json_impl(path, backup_dir)
    }
}
