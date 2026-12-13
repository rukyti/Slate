//! Keeps the OS sign-in registration in sync with `settings.general.launch_on_startup`.
//! Windows: HKCU\Software\Microsoft\Windows\CurrentVersion\Run (per-user, no admin).
//! Linux: ~/.config/autostart/<name>.desktop (XDG autostart; the AppImage path is used when
//! running from an AppImage). Both launch with `--autostart` (widget + tray, no master, no
//! focus stealing).
use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

pub const AUTOSTART_ARG: &str = "--autostart";

/// Make the OS registration match `desired`. Returns a user-presentable error on failure.
pub fn sync(app: &AppHandle, desired: bool) -> Result<(), String> {
    let launcher = app.autolaunch();
    let current = launcher
        .is_enabled()
        .map_err(|e| format!("Could not read the sign-in launch setting: {e}"))?;
    if current == desired {
        return Ok(());
    }
    let result = if desired {
        launcher.enable()
    } else {
        launcher.disable()
    };
    match result {
        Ok(()) => {
            log::info!(
                "launch at sign-in {}",
                if desired { "enabled" } else { "disabled" }
            );
            Ok(())
        }
        Err(e) => Err(format!(
            "Could not {} launching Slate at sign-in: {e}",
            if desired { "enable" } else { "disable" }
        )),
    }
}
