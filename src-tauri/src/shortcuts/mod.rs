//! Global shortcuts (Rust side only; the frontend gets no global-shortcut permissions).
//!
//! Registration goes through tauri-plugin-global-shortcut, which dispatches to the main
//! thread and waits. To avoid deadlocks the registry's table lock is never held across a
//! plugin call (the hotkey handler, which may run on the main thread, reads the table).
//! A separate `op` mutex serialises whole sync/test operations.
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Mutex;

use slate_core::models::{ShortcutAction, ShortcutSettings, ShortcutStatus};
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_global_shortcut::{
    Code, GlobalShortcut, Modifiers, Shortcut, ShortcutEvent, ShortcutState,
};

use crate::platform::SessionInfo;
use crate::state::lock;

#[derive(Debug, Clone, Default)]
struct Entry {
    /// Accelerator as configured (None = disabled).
    accelerator: Option<String>,
    /// Registered with the OS.
    registered: Option<Shortcut>,
    error: Option<String>,
}

#[derive(Default)]
pub struct ShortcutRegistry {
    op: Mutex<()>,
    table: Mutex<HashMap<ShortcutAction, Entry>>,
}

pub fn accelerator_of(s: &ShortcutSettings, a: ShortcutAction) -> Option<&String> {
    match a {
        ShortcutAction::QuickAdd => s.quick_add.as_ref(),
        ShortcutAction::OpenMaster => s.open_master.as_ref(),
        ShortcutAction::ToggleWidget => s.toggle_widget.as_ref(),
    }
}

fn label(a: ShortcutAction) -> &'static str {
    match a {
        ShortcutAction::QuickAdd => "Add task",
        ShortcutAction::OpenMaster => "Open Slate",
        ShortcutAction::ToggleWidget => "Show/hide widget",
    }
}

fn is_function_key(c: Code) -> bool {
    use Code::*;
    matches!(
        c,
        F1 | F2
            | F3
            | F4
            | F5
            | F6
            | F7
            | F8
            | F9
            | F10
            | F11
            | F12
            | F13
            | F14
            | F15
            | F16
            | F17
            | F18
            | F19
            | F20
            | F21
            | F22
            | F23
            | F24
    )
}

/// Parse and sanity-check an accelerator. Requires Ctrl, Alt or Super (or a function key)
/// so that ordinary typing is never captured.
pub fn validate_accelerator(s: &str) -> Result<Shortcut, String> {
    let t = s.trim();
    if t.is_empty() {
        return Err("Enter a key combination, e.g. Ctrl+Alt+N.".into());
    }
    let sc = Shortcut::from_str(t).map_err(|e| format!("\"{t}\" is not a valid shortcut: {e}"))?;
    let primary = sc
        .mods
        .intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER | Modifiers::META);
    if !primary && !is_function_key(sc.key) {
        return Err("Use Ctrl, Alt or Super (Windows key) together with a key, so normal typing is not intercepted.".into());
    }
    if matches!(
        sc.key,
        Code::ControlLeft
            | Code::ControlRight
            | Code::AltLeft
            | Code::AltRight
            | Code::ShiftLeft
            | Code::ShiftRight
            | Code::MetaLeft
            | Code::MetaRight
    ) {
        return Err("A shortcut needs a non-modifier key.".into());
    }
    Ok(sc)
}

fn register_failure_text(acc: &str, err: &str) -> String {
    format!(
        "Could not register {acc}: it is probably already used by another application or reserved by the system. \
         Choose a different combination. ({err})"
    )
}

fn plugin(app: &AppHandle) -> Option<tauri::State<'_, GlobalShortcut<Wry>>> {
    app.try_state::<GlobalShortcut<Wry>>()
}

impl ShortcutRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Action bound to a pressed shortcut (called from the plugin's handler).
    pub fn action_for(&self, sc: &Shortcut) -> Option<ShortcutAction> {
        lock(&self.table)
            .iter()
            .find(|(_, e)| e.registered.is_some_and(|r| r.id() == sc.id()))
            .map(|(a, _)| *a)
    }

    /// Make OS registrations match `settings`, touching only changed entries.
    pub fn sync(&self, app: &AppHandle, settings: &ShortcutSettings) {
        let _op = lock(&self.op);
        let Some(gs) = plugin(app) else { return }; // unsupported session: nothing registered
        for action in ShortcutAction::ALL.iter().copied() {
            let desired = accelerator_of(settings, action).cloned();
            let current = lock(&self.table).get(&action).cloned().unwrap_or_default();
            // Unchanged and working: leave it alone. Failed entries are retried on every sync
            // (the other application may have released the combination meanwhile).
            if current.accelerator == desired && (current.registered.is_some() || desired.is_none())
            {
                continue;
            }
            if let Some(old) = current.registered {
                if let Err(e) = gs.unregister(old) {
                    log::warn!("could not unregister {} shortcut: {e}", action.as_str());
                }
            }
            let mut entry = Entry {
                accelerator: desired.clone(),
                registered: None,
                error: None,
            };
            if let Some(acc) = desired {
                match validate_accelerator(&acc) {
                    Err(msg) => entry.error = Some(msg),
                    Ok(sc) => {
                        let clash = lock(&self.table)
                            .iter()
                            .find(|(a, e)| {
                                **a != action && e.registered.is_some_and(|r| r.id() == sc.id())
                            })
                            .map(|(a, _)| *a);
                        if let Some(other) = clash {
                            entry.error = Some(format!(
                                "{acc} is already used by Slate for \"{}\".",
                                label(other)
                            ));
                        } else {
                            match gs.register(sc) {
                                Ok(()) => entry.registered = Some(sc),
                                Err(e) => {
                                    entry.error = Some(register_failure_text(&acc, &e.to_string()))
                                }
                            }
                        }
                    }
                }
            }
            match &entry.error {
                Some(_) => log::warn!("{} shortcut not registered", action.as_str()),
                None if entry.registered.is_some() => {
                    log::info!("{} shortcut registered", action.as_str())
                }
                None => {}
            }
            lock(&self.table).insert(action, entry);
        }
    }

    pub fn statuses(
        &self,
        session: &SessionInfo,
        settings: &ShortcutSettings,
    ) -> Vec<ShortcutStatus> {
        let unsupported = session.global_shortcuts_unsupported_reason();
        let table = lock(&self.table);
        ShortcutAction::ALL
            .iter()
            .map(|&action| {
                let accelerator = accelerator_of(settings, action).cloned();
                if let Some(reason) = &unsupported {
                    return ShortcutStatus {
                        action,
                        accelerator,
                        registered: false,
                        error: Some(reason.clone()),
                    };
                }
                let e = table.get(&action).cloned().unwrap_or_default();
                let registered = e.registered.is_some() && e.accelerator == accelerator;
                let error = if accelerator.is_none() { None } else { e.error };
                ShortcutStatus {
                    action,
                    accelerator,
                    registered,
                    error,
                }
            })
            .collect()
    }

    /// Validate and try an accelerator without saving it (registered, then released at once).
    pub fn test(
        &self,
        app: &AppHandle,
        session: &SessionInfo,
        action: ShortcutAction,
        accelerator: &str,
    ) -> ShortcutStatus {
        let acc = accelerator.trim().to_string();
        let status = |registered: bool, error: Option<String>| ShortcutStatus {
            action,
            accelerator: Some(acc.clone()),
            registered,
            error,
        };
        if let Some(reason) = session.global_shortcuts_unsupported_reason() {
            return status(false, Some(reason));
        }
        let sc = match validate_accelerator(&acc) {
            Ok(sc) => sc,
            Err(msg) => return status(false, Some(msg)),
        };
        let _op = lock(&self.op);
        {
            let table = lock(&self.table);
            if let Some((other, _)) = table
                .iter()
                .find(|(_, e)| e.registered.is_some_and(|r| r.id() == sc.id()))
            {
                // Already ours: fine for the same action, a conflict for another.
                return if *other == action {
                    status(true, None)
                } else {
                    status(
                        false,
                        Some(format!(
                            "{acc} is already used by Slate for \"{}\".",
                            label(*other)
                        )),
                    )
                };
            }
        }
        let Some(gs) = plugin(app) else {
            return status(false, Some("Global shortcuts are not available.".into()));
        };
        match gs.register(sc) {
            Ok(()) => {
                if let Err(e) = gs.unregister(sc) {
                    log::warn!("could not release test shortcut: {e}");
                }
                status(true, None)
            }
            Err(e) => status(false, Some(register_failure_text(&acc, &e.to_string()))),
        }
    }
}

/// Handler installed with the plugin builder: runs the bound action on key press.
pub fn handle(app: &AppHandle, sc: &Shortcut, ev: ShortcutEvent) {
    if ev.state != ShortcutState::Pressed {
        return;
    }
    let Some(state) = app.try_state::<crate::state::AppState>() else {
        return;
    };
    let Some(action) = state.shortcuts.action_for(sc) else {
        return;
    };
    log::debug!("shortcut {}", action.as_str());
    crate::windows::defer(app, move |app| crate::run_action(app, action));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_default_shortcuts() {
        for s in [
            "Ctrl+Alt+N",
            "Ctrl+Alt+S",
            "Ctrl+Alt+W",
            "Super+Shift+T",
            "F9",
            "Alt+F2",
            "ctrl+alt+n",
        ] {
            assert!(validate_accelerator(s).is_ok(), "{s}");
        }
    }

    #[test]
    fn rejects_typing_keys_and_garbage() {
        assert!(validate_accelerator("N").is_err());
        assert!(validate_accelerator("Shift+N").is_err());
        assert!(validate_accelerator("").is_err());
        assert!(validate_accelerator("Ctrl+Alt+").is_err());
        assert!(validate_accelerator("Ctrl+Banana").is_err());
        assert!(validate_accelerator("Ctrl+N+M").is_err());
    }

    #[test]
    fn same_combination_has_same_id_regardless_of_spelling() {
        let a = validate_accelerator("Ctrl+Alt+N").unwrap();
        let b = validate_accelerator("alt+control+n").unwrap();
        assert_eq!(a.id(), b.id());
    }

    #[test]
    fn unsupported_session_reports_every_action() {
        let reg = ShortcutRegistry::new();
        let session = SessionInfo {
            session_type: "wayland".into(),
            desktop: Some("KDE".into()),
            forced_x11: false,
        };
        let st = reg.statuses(&session, &ShortcutSettings::default());
        assert_eq!(st.len(), 3);
        assert!(st
            .iter()
            .all(|s| !s.registered && s.error.as_deref().is_some_and(|e| e.contains("slate --"))));
    }
}
