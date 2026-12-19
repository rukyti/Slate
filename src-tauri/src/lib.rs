//! Slate desktop shell: commands, scheduler thread, tray, global shortcuts, notifications,
//! autostart and window/platform integration around the `slate-core` store.
mod autostart;
mod cli;
mod commands;
mod events;
mod logging;
mod notifications;
mod platform;
mod scheduler;
mod shortcuts;
mod state;
mod tray;
mod windows;

use slate_core::models::ShortcutAction;
use tauri::{AppHandle, Manager, RunEvent};

use crate::cli::LaunchFlags;
use crate::platform::SessionInfo;
use crate::state::{AppPaths, AppState};

/// Best-effort target description for app_info (avoids a build script).
pub fn target_triple() -> String {
    let env = if cfg!(target_env = "msvc") {
        "msvc"
    } else if cfg!(target_env = "gnu") {
        "gnu"
    } else if cfg!(target_env = "musl") {
        "musl"
    } else {
        "unknown"
    };
    format!(
        "{}-{}-{}",
        std::env::consts::ARCH,
        std::env::consts::OS,
        env
    )
}

/// Run a global-shortcut / CLI action.
pub fn run_action(app: &AppHandle, action: ShortcutAction) {
    let r = match action {
        ShortcutAction::QuickAdd => windows::open_quick_add(app),
        ShortcutAction::OpenMaster => windows::open_master(app, None),
        ShortcutAction::ToggleWidget => windows::toggle_widget(app),
    };
    if let Err(e) = r {
        log::warn!("{} failed: {}", action.as_str(), e.code);
    }
}

/// Orderly shutdown: let note text save its last edits, persist pending window geometry,
/// stop background threads, exit.
pub fn exit(app: &AppHandle) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use tauri::Emitter;
    static EXITING: AtomicBool = AtomicBool::new(false);
    if EXITING.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = app.emit(events::FLUSH_NOTES_EVENT, ());
    // Off the main thread, so the windows can still reach their save commands meanwhile.
    windows::defer(app, |app| {
        std::thread::sleep(std::time::Duration::from_millis(700));
        if let Some(state) = app.try_state::<AppState>() {
            state.positions.flush(app);
            state.positions.stop();
            state.scheduler.stop();
        }
        log::info!("exiting");
        log::logger().flush();
        app.exit(0);
    });
}

/// Second launch (single instance): act on the forwarded flags. A plain launch brings Slate
/// forward as it was: the dashboard if it is open, otherwise the sticky.
fn on_second_instance(app: &AppHandle, argv: Vec<String>) {
    let flags = cli::parse_argv(&argv);
    log::info!("second launch forwarded ({flags:?})");
    windows::defer(app, move |app| {
        if flags.is_plain() {
            if app.get_webview_window(windows::MASTER).is_some() {
                run_action(app, ShortcutAction::OpenMaster);
            } else if let Err(e) = windows::show_widget(app, true, true) {
                log::warn!("show widget failed: {}", e.code);
            }
            return;
        }
        if flags.toggle_widget {
            run_action(app, ShortcutAction::ToggleWidget);
        }
        if flags.open {
            run_action(app, ShortcutAction::OpenMaster);
        }
        if flags.quick_add {
            run_action(app, ShortcutAction::QuickAdd);
        }
    });
}

/// First-launch window decisions.
fn initial_windows(app: &AppHandle, flags: LaunchFlags) {
    let state = app.state::<AppState>();
    let settings = state.settings();
    let tray = state.tray_available();
    let want_widget = (settings.widget.visible && settings.general.start_with_widget_visible)
        || flags.toggle_widget
        || !tray;
    let mut widget_shown = false;
    if want_widget {
        match windows::ensure_widget(app, !flags.autostart) {
            Ok(_) => widget_shown = true,
            Err(e) => log::error!("widget could not be created: {}", e.code),
        }
    }
    // Sticky notes left open last time come back at their saved positions (after the widget,
    // so a new note without a saved position can cascade from it).
    windows::notes::reopen_open_notes(app);
    let recovery = !state.has_store();
    if recovery && !flags.autostart {
        // Show the problem instead of a silently empty widget.
        if let Err(e) = windows::open_master(app, Some("settings")) {
            log::error!("master could not be opened: {}", e.code);
        }
    } else if flags.open || (flags.is_plain() && !flags.autostart && !widget_shown) {
        run_action(app, ShortcutAction::OpenMaster);
    }
    if flags.quick_add {
        run_action(app, ShortcutAction::QuickAdd);
    }
}

fn setup(
    app: &mut tauri::App,
    flags: LaunchFlags,
    session: SessionInfo,
) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    let data_dir = app.path().app_data_dir()?;
    let paths = AppPaths::new(data_dir);
    logging::init(&paths.log_dir);
    log::info!(
        "Slate {} ({}, {}) starting; session={} desktop={} xwayland_forced={} autostart={}",
        app.package_info().version,
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        target_triple(),
        session.session_type,
        session.desktop.as_deref().unwrap_or("-"),
        session.forced_x11,
        flags.autostart
    );
    app.manage(AppState::new(paths, session));
    let state = app.state::<AppState>();

    let tray = tray::create(&handle);
    log::info!("tray available: {tray}");

    let settings = state.settings();
    state.shortcuts.sync(&handle, &settings.shortcuts);
    if state.has_store() {
        if let Err(msg) = autostart::sync(&handle, settings.general.launch_on_startup) {
            log::warn!("{msg}");
        }
    }

    state.positions.start(handle.clone());
    initial_windows(&handle, flags);
    state.scheduler.start(handle);
    Ok(())
}

pub fn run() {
    let flags = cli::parse(std::env::args().skip(1));
    let context = tauri::generate_context!();

    // Linux: decide GDK_BACKEND before GTK is initialised (tao calls gtk::init when the
    // event loop is created inside Builder::build) and while still single-threaded.
    #[cfg(target_os = "linux")]
    let forced_x11 = {
        let early_dir = if context.config().app.app_directories_override.is_none() {
            dirs::data_dir().map(|d| d.join(&context.config().identifier))
        } else {
            None
        };
        platform::linux::prefer_low_memory_webkit();
        platform::linux::maybe_force_x11(early_dir.as_deref())
    };
    #[cfg(not(target_os = "linux"))]
    let forced_x11 = false;
    let session = SessionInfo::detect(forced_x11);

    let mut builder = tauri::Builder::default()
        // Must be first: a second process forwards its arguments and exits here.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            on_second_instance(app, argv)
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![autostart::AUTOSTART_ARG]),
        ));
    if session.global_shortcuts_unsupported_reason().is_none() {
        builder = builder.plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(shortcuts::handle)
                .build(),
        );
    }
    let app = builder
        .on_window_event(windows::on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::windows::app_info,
            commands::windows::log_frontend_error,
            commands::windows::platform_info,
            commands::occurrences::widget_view,
            commands::occurrences::today_progress,
            commands::occurrences::get_occurrence,
            commands::occurrences::complete_occurrence,
            commands::occurrences::uncomplete_occurrence,
            commands::occurrences::skip_occurrence,
            commands::occurrences::unskip_occurrence,
            commands::occurrences::delay_occurrence,
            commands::occurrences::undo_delay,
            commands::occurrences::correct_occurrence,
            commands::tasks::create_task,
            commands::tasks::update_task,
            commands::tasks::get_task,
            commands::tasks::list_tasks,
            commands::tasks::duplicate_task,
            commands::tasks::archive_task,
            commands::tasks::restore_task,
            commands::tasks::delete_task,
            commands::tasks::set_task_paused,
            commands::tasks::set_priority,
            commands::tasks::reorder_tasks,
            commands::tasks::task_detail,
            commands::tasks::list_categories,
            commands::tasks::create_category,
            commands::tasks::delete_category,
            commands::reporting::overview_stats,
            commands::reporting::heatmap,
            commands::reporting::query_library,
            commands::reporting::calendar_month,
            commands::reporting::day_detail,
            commands::reporting::recent_events,
            commands::schedule::list_templates,
            commands::schedule::save_template,
            commands::schedule::delete_template,
            commands::schedule::week_schedule,
            commands::schedule::set_week_blocks,
            commands::schedule::apply_template_to_weeks,
            commands::schedule::reset_week,
            commands::schedule::save_week_as_template,
            commands::schedule::add_event,
            commands::schedule::delete_event,
            commands::schedule::commitments_between,
            commands::schedule::check_deadline,
            commands::schedule::week_agenda,
            commands::notes::list_notes,
            commands::notes::get_note,
            commands::notes::create_note,
            commands::notes::save_note_content,
            commands::notes::set_note_color,
            commands::notes::set_note_always_on_top,
            commands::notes::set_note_tasks_open,
            commands::notes::open_note,
            commands::notes::get_widget_note,
            commands::notes::save_widget_note,
            commands::notes::close_note,
            commands::notes::show_all_notes,
            commands::notes::archive_note,
            commands::notes::restore_note,
            commands::notes::delete_note,
            commands::notes::note_text_to_task,
            commands::settings::get_settings,
            commands::settings::update_settings,
            commands::settings::shortcut_status,
            commands::settings::test_shortcut,
            commands::windows::open_master,
            commands::windows::open_quick_add,
            commands::windows::close_quick_add,
            commands::windows::set_widget_visible,
            commands::windows::switch_to_dashboard,
            commands::windows::switch_to_sticky,
            commands::windows::minimize_widget,
            commands::windows::reset_widget_position,
            commands::windows::exit_app,
            commands::data::backup_now,
            commands::data::list_backups,
            commands::data::restore_backup,
            commands::data::restore_backup_from_file,
            commands::data::export_json,
            commands::data::export_csv,
            commands::data::import_json,
            commands::data::open_data_dir,
            commands::data::open_backup_dir,
        ])
        .setup(move |app| setup(app, flags, session))
        .build(context);
    let app = match app {
        Ok(a) => a,
        Err(e) => {
            log::error!("Slate failed to start: {e}");
            eprintln!("Slate failed to start: {e}");
            std::process::exit(1);
        }
    };
    app.run(|app, event| match event {
        // Closing the last window (master closed, widget hidden) must not quit: the tray keeps
        // Slate reachable. Explicit exits (`exit()`) carry an exit code and proceed.
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        RunEvent::Exit => {
            if let Some(state) = app.try_state::<AppState>() {
                state.scheduler.stop();
                state.positions.stop();
            }
            log::logger().flush();
        }
        _ => {}
    });
}
