pub mod commands;
pub mod database;
pub mod dependencies;
pub mod error;
pub mod execution;
pub mod logging;
pub mod models;
pub mod security;
pub mod updater;
pub mod validation;

use std::sync::atomic::Ordering;
use tauri::{Manager, RunEvent, WindowEvent};

use commands::{apply_fullscreen_lock, WindowLockState};
use database::Database;
use security::AuthSession;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default());
            let db_path = data_dir.join("vexel.db");
            let db = Database::open(&db_path).expect("Failed to initialize VEXEL SQLite database");
            let _ = db.resume_timer_session();

            let app_settings = db.get_settings().unwrap_or_default();
            let startup_fs = app_settings.startup_fullscreen;
            let locked_fs = app_settings.fullscreen_locked;

            let lock_state = WindowLockState::default();
            lock_state.locked.store(locked_fs, Ordering::SeqCst);

            app.manage(db);
            app.manage(AuthSession::default());
            app.manage(lock_state);
            app.manage(commands::AppDataDir(data_dir));

            if let Some(window) = app.get_webview_window("main") {
                if locked_fs {
                    let state = app.state::<WindowLockState>();
                    apply_fullscreen_lock(app.handle(), &window, &state, true);
                } else if startup_fs {
                    let _ = window.set_fullscreen(true);
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
                if let Some(db) = window.app_handle().try_state::<Database>() {
                    let _ = db.pause_timer_session();
                }
            }
            WindowEvent::Focused(true) => {
                let app = window.app_handle();
                if let Some(state) = app.try_state::<WindowLockState>() {
                    if state.locked.load(Ordering::SeqCst) {
                        if let Some(ww) = app.get_webview_window(window.label()) {
                            apply_fullscreen_lock(app, &ww, &state, true);
                        }
                    }
                }
            }
            WindowEvent::Resized(_) => {
                let app = window.app_handle();
                if let Some(state) = app.try_state::<WindowLockState>() {
                    if state.locked.load(Ordering::SeqCst) {
                        #[cfg(not(target_os = "macos"))]
                        if !window.is_fullscreen().unwrap_or(false) {
                            let _ = window.set_fullscreen(true);
                        }
                        #[cfg(target_os = "macos")]
                        if !state.simple_fs_active.load(Ordering::SeqCst)
                            && !window.is_fullscreen().unwrap_or(false)
                        {
                            if let Some(ww) = app.get_webview_window(window.label()) {
                                apply_fullscreen_lock(app, &ww, &state, true);
                            }
                        }
                    }
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_quiz_state,
            commands::import_question_pack,
            commands::reload_question_pack,
            commands::set_current_question,
            commands::set_selected_language,
            commands::start_quiz,
            commands::checkpoint_timer,
            commands::get_code_draft,
            commands::save_code_draft,
            commands::reset_code_draft,
            commands::execute_run_examples,
            commands::execute_submit_solution,
            commands::get_submission_history,
            commands::unlock_settings,
            commands::lock_settings,
            commands::is_settings_unlocked,
            commands::get_app_settings,
            commands::update_app_settings,
            commands::reset_quiz_timer,
            commands::reset_points,
            commands::reset_all_progress,
            commands::reset_entire_quiz,
            commands::add_manual_points_adjustment,
            commands::get_manual_adjustments,
            commands::clear_cached_exec_files,
            commands::detect_dependencies,
            commands::get_installer_plan,
            commands::download_dependency_installer,
            commands::launch_dependency_installer,
            commands::get_pack_log_path,
            commands::open_pack_log_file,
            commands::check_for_app_updates,
            commands::download_app_update,
            commands::launch_app_update,
        ])
        .build(tauri::generate_context!())
        .expect("Error while building VEXEL application")
        .run(|app_handle, event| match event {
            RunEvent::ExitRequested { .. } | RunEvent::Exit => {
                security::windows_kiosk::set_windows_kiosk_hook(false);
                if let Some(db) = app_handle.try_state::<Database>() {
                    let _ = db.pause_timer_session();
                }
            }
            _ => {}
        });
}
