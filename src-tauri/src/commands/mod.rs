//! Tauri commands. `src/services/api.ts` is the contract: one command per function, same
//! snake_case name, camelCase argument names (Tauri's default mapping). All input is
//! validated here or in slate-core; errors are `{code, message}` (`ErrorPayload`).
//!
//! Store-backed commands use `#[tauri::command(async)]` so they run on Tauri's thread pool
//! instead of the main (UI) thread.
pub mod data;
pub mod notes;
pub mod occurrences;
pub mod reporting;
pub mod schedule;
pub mod settings;
pub mod tasks;
pub mod windows;

use slate_core::{CoreResult, Store};
use tauri::{AppHandle, Manager};

use crate::events;
use crate::state::{invalid, AppState, CmdResult};

/// Run a mutating store operation, then broadcast the change and wake the scheduler.
pub(crate) fn mutate<T>(
    app: &AppHandle,
    scopes: &[&str],
    f: impl FnOnce(&mut Store) -> CoreResult<T>,
) -> CmdResult<T> {
    let value = app.state::<AppState>().write(f)?;
    events::changed(app, scopes);
    Ok(value)
}

pub(crate) fn check_id(id: i64) -> CmdResult<i64> {
    if id > 0 {
        Ok(id)
    } else {
        Err(invalid("id must be a positive integer"))
    }
}

/// Trim optional free text; empty becomes None. Enforces a length limit (characters).
pub(crate) fn opt_text(
    v: Option<String>,
    max_chars: usize,
    field: &str,
) -> CmdResult<Option<String>> {
    match v.map(|s| s.trim().to_string()) {
        None => Ok(None),
        Some(s) if s.is_empty() => Ok(None),
        Some(s) if s.chars().count() > max_chars => Err(invalid(format!(
            "{field} must be at most {max_chars} characters"
        ))),
        Some(s) => Ok(Some(s)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_and_text_validation() {
        assert!(check_id(0).is_err());
        assert!(check_id(-3).is_err());
        assert_eq!(check_id(7).unwrap(), 7);
        assert_eq!(opt_text(Some("  ".into()), 10, "x").unwrap(), None);
        assert_eq!(
            opt_text(Some(" hi ".into()), 10, "x").unwrap(),
            Some("hi".into())
        );
        assert!(opt_text(Some("abcdefghijk".into()), 10, "x").is_err());
        assert_eq!(opt_text(None, 10, "x").unwrap(), None);
    }
}
