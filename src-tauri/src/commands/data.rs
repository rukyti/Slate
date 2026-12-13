//! Backups, restore, export, import and opening data folders.
//!
//! File paths never come from the frontend: dialogs are opened here (tauri-plugin-dialog's
//! Rust API, on a blocking worker so neither the main thread nor the async runtime is
//! blocked) and `restore_backup` only accepts the plain file name of a backup that exists in
//! the backup directory.
use std::path::{Path, PathBuf};

use slate_core::models::{BackupInfo, BackupKind, ExportResult, ImportReport};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tauri_plugin_opener::OpenerExt;

use crate::commands::settings::apply as apply_settings;
use crate::events::{
    self, SCOPE_CATEGORIES, SCOPE_DATA, SCOPE_NOTES, SCOPE_OCCURRENCES, SCOPE_SETTINGS, SCOPE_TASKS,
};
use crate::state::{core_err, invalid, payload, AppState, CmdResult};

const RESTORE_SCOPES: &[&str] = &[
    SCOPE_DATA,
    SCOPE_TASKS,
    SCOPE_OCCURRENCES,
    SCOPE_CATEGORIES,
    SCOPE_SETTINGS,
    SCOPE_NOTES,
];

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> CmdResult<T> + Send + 'static,
) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| payload("internal", format!("background task failed: {e}")))?
}

fn to_path(p: FilePath) -> CmdResult<PathBuf> {
    p.into_path()
        .map_err(|e| invalid(format!("unsupported file location: {e}")))
}

fn ensure_extension(mut p: PathBuf, ext: &str) -> PathBuf {
    let has = p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext));
    if !has {
        let mut name = p.file_name().map(|n| n.to_os_string()).unwrap_or_default();
        name.push(".");
        name.push(ext);
        p.set_file_name(name);
    }
    p
}

/// A backup file name as listed by `list_backups`: a single path component, no separators,
/// no parent references, no drive prefix.
pub fn is_plain_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':', '\0'])
        && Path::new(name).file_name().is_some_and(|f| f == name)
}

#[tauri::command(async)]
pub fn backup_now(state: State<'_, AppState>) -> CmdResult<BackupInfo> {
    let dir = state.paths.backup_dir.clone();
    let info = state.read(|s| s.backup_now(&dir, BackupKind::Manual))?;
    log::info!("manual backup written");
    Ok(info)
}

#[tauri::command(async)]
pub fn list_backups(state: State<'_, AppState>) -> CmdResult<Vec<BackupInfo>> {
    // Works in recovery mode (no store needed).
    slate_core::data::list_backups(&state.paths.backup_dir).map_err(core_err)
}

fn after_restore(app: &AppHandle) {
    // The restored database carries its own settings: apply all of them.
    let new = app.state::<AppState>().settings();
    if let Some(msg) = apply_settings(app, None, &new) {
        log::warn!("{msg}");
    }
    // Note windows follow the restored notes' open flags.
    crate::windows::notes::sync_windows(app);
    events::changed(app, RESTORE_SCOPES);
}

/// Restore a backup from the backup directory, by file name. The UI confirms first.
#[tauri::command(async)]
pub fn restore_backup(app: AppHandle, file_name: String) -> CmdResult<BackupInfo> {
    let state = app.state::<AppState>();
    let name = file_name.trim();
    if !is_plain_file_name(name) {
        return Err(invalid("not a backup file name"));
    }
    let listed = slate_core::data::list_backups(&state.paths.backup_dir).map_err(core_err)?;
    let entry = listed
        .into_iter()
        .find(|b| b.file_name == name)
        .ok_or_else(|| payload("not_found", "backup not found"))?;
    let path = state.paths.backup_dir.join(&entry.file_name);
    let safety = state.restore_from(&path)?;
    log::info!("backup restored");
    after_restore(&app);
    Ok(safety)
}

#[tauri::command]
pub async fn restore_backup_from_file(
    app: AppHandle,
    window: WebviewWindow,
) -> CmdResult<Option<BackupInfo>> {
    let dialog = app
        .dialog()
        .file()
        .set_title("Restore a Slate backup")
        .add_filter("Slate backup", &["sqlite3", "sqlite", "db"])
        .set_parent(&window);
    let picked = blocking(move || Ok(dialog.blocking_pick_file())).await?;
    let Some(fp) = picked else { return Ok(None) };
    let path = to_path(fp)?;
    let app2 = app.clone();
    let safety = blocking(move || app2.state::<AppState>().restore_from(&path)).await?;
    log::info!("backup restored from external file");
    after_restore(&app);
    Ok(Some(safety))
}

fn default_export_name(ext: &str) -> String {
    format!(
        "slate-export-{}.{ext}",
        chrono::Local::now().format("%Y-%m-%d")
    )
}

async fn export(
    app: AppHandle,
    window: WebviewWindow,
    ext: &'static str,
    label: &'static str,
) -> CmdResult<Option<ExportResult>> {
    let dialog = app
        .dialog()
        .file()
        .set_title(format!("Export {label}"))
        .set_file_name(default_export_name(ext))
        .add_filter(label, &[ext])
        .set_parent(&window);
    let picked = blocking(move || Ok(dialog.blocking_save_file())).await?;
    let Some(fp) = picked else { return Ok(None) };
    let path = ensure_extension(to_path(fp)?, ext);
    let result = blocking(move || {
        app.state::<AppState>().read(|s| {
            if ext == "json" {
                s.export_json(&path)
            } else {
                s.export_csv(&path)
            }
        })
    })
    .await?;
    log::info!("{ext} export written ({} rows)", result.rows);
    Ok(Some(result))
}

#[tauri::command]
pub async fn export_json(app: AppHandle, window: WebviewWindow) -> CmdResult<Option<ExportResult>> {
    export(app, window, "json", "JSON").await
}

#[tauri::command]
pub async fn export_csv(app: AppHandle, window: WebviewWindow) -> CmdResult<Option<ExportResult>> {
    export(app, window, "csv", "CSV").await
}

#[tauri::command]
pub async fn import_json(app: AppHandle, window: WebviewWindow) -> CmdResult<Option<ImportReport>> {
    let dialog = app
        .dialog()
        .file()
        .set_title("Import tasks from a Slate JSON export")
        .add_filter("JSON", &["json"])
        .set_parent(&window);
    let picked = blocking(move || Ok(dialog.blocking_pick_file())).await?;
    let Some(fp) = picked else { return Ok(None) };
    let path = to_path(fp)?;
    let app2 = app.clone();
    let report = blocking(move || {
        let state = app2.state::<AppState>();
        let backup_dir = state.paths.backup_dir.clone();
        state.write(|s| s.import_json(&path, &backup_dir))
    })
    .await?;
    log::info!(
        "import finished: {} tasks added, {} skipped",
        report.tasks_added,
        report.tasks_skipped
    );
    events::changed(
        &app,
        &[
            SCOPE_DATA,
            SCOPE_TASKS,
            SCOPE_OCCURRENCES,
            SCOPE_CATEGORIES,
            SCOPE_NOTES,
        ],
    );
    Ok(Some(report))
}

fn open_dir(app: &AppHandle, dir: &Path) -> CmdResult<()> {
    std::fs::create_dir_all(dir)
        .map_err(|e| payload("io", format!("cannot create folder: {e}")))?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| payload("io", format!("could not open the folder: {e}")))
}

#[tauri::command(async)]
pub fn open_data_dir(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    open_dir(&app, &state.paths.data_dir)
}

#[tauri::command(async)]
pub fn open_backup_dir(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    open_dir(&app, &state.paths.backup_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_names_reject_traversal() {
        assert!(is_plain_file_name("slate-2026-12-12-auto.sqlite3"));
        for bad in [
            "",
            ".",
            "..",
            "../x.sqlite3",
            "a/b",
            "a\\b",
            "C:x",
            "/etc/passwd",
            "x\0y",
        ] {
            assert!(!is_plain_file_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn export_extension_is_enforced() {
        assert_eq!(
            ensure_extension(PathBuf::from("/tmp/out"), "json"),
            PathBuf::from("/tmp/out.json")
        );
        assert_eq!(
            ensure_extension(PathBuf::from("/tmp/out.JSON"), "json"),
            PathBuf::from("/tmp/out.JSON")
        );
        assert_eq!(
            ensure_extension(PathBuf::from("/tmp/out.txt"), "csv"),
            PathBuf::from("/tmp/out.txt.csv")
        );
    }
}
