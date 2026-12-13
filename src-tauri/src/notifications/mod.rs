//! Native notification delivery. Planning and de-duplication live in slate-core; the
//! scheduler records each notification before calling `deliver`, so failures here only
//! lose that one notification (logged by kind, never by content) and never repeat it.
use slate_core::engine::PendingNotification;
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

pub fn deliver(app: &AppHandle, list: &[PendingNotification]) {
    for n in list {
        let result = app
            .notification()
            .builder()
            .title(&n.title)
            .body(&n.body)
            .show();
        match result {
            Ok(()) => log::info!("delivered {} notification", n.kind),
            Err(e) => log::warn!("could not show {} notification: {e}", n.kind),
        }
    }
}
