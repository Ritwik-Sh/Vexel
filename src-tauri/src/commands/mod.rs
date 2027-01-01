use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_opener::OpenerExt;

use crate::database::Database;
use crate::dependencies::{build_installer_plan, detect_all, download_installer, launch_installer};
use crate::error::{AppError, AppResult};
use crate::execution::{clear_exec_cache, run_examples, run_hidden_testcases};
use crate::logging::{
    ensure_pack_log_header, log_manual_adjustment, log_pack_event, log_submission,
};
use crate::models::{
    AppSettings, DependencyReport, DownloadResult, ImportPackResponse, InstallerPlan,
    ManualAdjustment, QuestionScoreState, QuizState, RunExamplesResponse, SubmissionHistoryItem,
    SubmitSolutionResponse, ValidationErrorItem,
};
use crate::security::{verify_password, AuthSession};
use crate::validation::validate_pack_json;

/// Holds the resolved OS application data directory for storing readable per-pack logs.
pub struct AppDataDir(pub PathBuf);

/// Tracks window fullscreen-lock state natively so macOS transitions cleanly
/// between standard Space fullscreen and kiosk-style simple fullscreen.
#[derive(Default)]
pub struct WindowLockState {
    pub locked: AtomicBool,
    pub simple_fs_active: AtomicBool,
}

#[cfg(target_os = "macos")]
static MACOS_KIOSK_ACTIVE: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "macos")]
fn set_macos_kiosk_presentation(app: &AppHandle, locked: bool) {
    // Avoid repeatedly re-applying AppKit presentation options (which rebuilds cursor rects).
    if MACOS_KIOSK_ACTIVE.swap(locked, Ordering::SeqCst) == locked {
        return;
    }
    let _ = app.run_on_main_thread(move || {
        use objc2_app_kit::{NSApplication, NSApplicationPresentationOptions};
        use objc2_foundation::MainThreadMarker;

        if let Some(mtm) = MainThreadMarker::new() {
            let ns_app = NSApplication::sharedApplication(mtm);
            let opts = if locked {
                NSApplicationPresentationOptions::HideDock
                    | NSApplicationPresentationOptions::HideMenuBar
                    | NSApplicationPresentationOptions::DisableProcessSwitching
                    | NSApplicationPresentationOptions::DisableHideApplication
            } else {
                NSApplicationPresentationOptions::Default
            };
            ns_app.setPresentationOptions(opts);
        }
    });
}

pub fn apply_fullscreen_lock(
    app: &AppHandle,
    window: &WebviewWindow,
    lock_state: &WindowLockState,
    locked: bool,
) {
    lock_state.locked.store(locked, Ordering::SeqCst);

    #[cfg(target_os = "macos")]
    {
        if locked {
            let already_simple = lock_state.simple_fs_active.load(Ordering::SeqCst);
            let already_fs = window.is_fullscreen().unwrap_or(false);
            if !already_simple && !already_fs {
                // Enter simple fullscreen (no separate macOS Space to swipe out of).
                let _ = window.set_simple_fullscreen(true);
                lock_state.simple_fs_active.store(true, Ordering::SeqCst);
            }
            // Apply strict kiosk options (hides Dock & Menu Bar, disables Cmd+Tab & Cmd+H)
            // AFTER set_simple_fullscreen so tao's AutoHide options are overridden.
            // If already in native fullscreen, do NOT exit it — just lock presentation options!
            set_macos_kiosk_presentation(app, true);
        } else {
            set_macos_kiosk_presentation(app, false);
            let was_simple = lock_state.simple_fs_active.swap(false, Ordering::SeqCst);
            if was_simple {
                let _ = window.set_simple_fullscreen(false);
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        if locked {
            let _ = window.set_fullscreen(true);
            let _ = window.set_minimizable(false);
            let _ = window.set_always_on_top(true);
            crate::security::windows_kiosk::set_windows_kiosk_hook(true);
        } else {
            crate::security::windows_kiosk::set_windows_kiosk_hook(false);
            let _ = window.set_always_on_top(false);
            let _ = window.set_minimizable(true);
            let _ = window.set_fullscreen(false);
        }
    }
}

// ============================================================================
// Quiz State & JSON Import
// ============================================================================

#[tauri::command]
pub fn get_quiz_state(db: State<'_, Database>) -> AppResult<QuizState> {
    db.get_quiz_state()
}

#[tauri::command]
pub fn import_question_pack(
    file_path: String,
    reset_progress: bool,
    db: State<'_, Database>,
    auth: State<'_, AuthSession>,
    data_dir: State<'_, AppDataDir>,
) -> AppResult<ImportPackResponse> {
    // Allow initial import freely when no pack is loaded yet; changing an active pack requires unlock.
    let existing = db.get_active_pack()?;
    if existing.is_some() {
        auth.require_unlocked()?;
    }

    do_import_pack(&file_path, reset_progress, false, &db, &data_dir.0, "PACK IMPORTED")
}

#[tauri::command]
pub fn reload_question_pack(
    db: State<'_, Database>,
    auth: State<'_, AuthSession>,
    data_dir: State<'_, AppDataDir>,
) -> AppResult<ImportPackResponse> {
    auth.require_unlocked()?;
    let Some((_, source_path, _)) = db.get_active_pack()? else {
        return Err(AppError::NotFound("No question pack is currently loaded.".into()));
    };
    do_import_pack(&source_path, false, true, &db, &data_dir.0, "PACK RELOADED")
}

fn do_import_pack(
    file_path: &str,
    reset_progress: bool,
    is_reload: bool,
    db: &Database,
    data_dir: &std::path::Path,
    event_label: &str,
) -> AppResult<ImportPackResponse> {
    let path = std::path::Path::new(file_path);
    if !path.exists() {
        return Ok(ImportPackResponse {
            ok: false,
            errors: vec![ValidationErrorItem {
                path: file_path.to_string(),
                message: "The selected JSON file does not exist.".to_string(),
            }],
            state: None,
        });
    }

    let raw_json = match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) => {
            return Ok(ImportPackResponse {
                ok: false,
                errors: vec![ValidationErrorItem {
                    path: file_path.to_string(),
                    message: format!("Could not read file: {err}"),
                }],
                state: None,
            });
        }
    };

    match validate_pack_json(&raw_json) {
        Ok(pack) => {
            let pack_id = if is_reload {
                db.reload_active_pack(file_path, &raw_json, &pack)?
            } else {
                db.import_active_pack(file_path, &raw_json, &pack, reset_progress)?
            };
            let _ = log_pack_event(
                data_dir,
                &pack_id,
                file_path,
                &pack,
                event_label,
                &format!("Loaded from '{file_path}' (reset_progress={reset_progress})."),
            );
            let state = db.get_quiz_state()?;
            Ok(ImportPackResponse {
                ok: true,
                errors: vec![],
                state: Some(state),
            })
        }
        Err(errors) => Ok(ImportPackResponse {
            ok: false,
            errors,
            state: None,
        }),
    }
}

#[tauri::command]
pub fn set_current_question(index: usize, db: State<'_, Database>) -> AppResult<()> {
    let Some((_, _, pack)) = db.get_active_pack()? else {
        return Err(AppError::NotFound("No question pack loaded.".into()));
    };
    if index >= pack.questions.len() {
        return Err(AppError::Validation("Question index out of bounds.".into()));
    }
    db.set_current_question(index)
}

#[tauri::command]
pub fn set_selected_language(language: String, db: State<'_, Database>) -> AppResult<()> {
    db.set_selected_language(&language)
}

#[tauri::command]
pub fn start_quiz(
    db: State<'_, Database>,
    data_dir: State<'_, AppDataDir>,
) -> AppResult<QuizState> {
    let Some((pack_id, source_path, pack)) = db.get_active_pack()? else {
        return Err(AppError::NotFound("No question pack loaded.".into()));
    };
    db.start_quiz()?;
    let _ = log_pack_event(
        &data_dir.0,
        &pack_id,
        &source_path,
        &pack,
        "QUIZ STARTED",
        "User clicked Start Quiz; elapsed and bonus timers started.",
    );
    db.get_quiz_state()
}

#[tauri::command]
pub fn checkpoint_timer(db: State<'_, Database>) -> AppResult<i64> {
    db.checkpoint_timer_session()
}

// ============================================================================
// Code Drafts (Autosave)
// ============================================================================

#[tauri::command]
pub fn get_code_draft(
    question_index: usize,
    language: String,
    db: State<'_, Database>,
) -> AppResult<Option<String>> {
    let Some((pack_id, _, _)) = db.get_active_pack()? else {
        return Ok(None);
    };
    db.get_code_draft(&pack_id, question_index, &language)
}

#[tauri::command]
pub fn save_code_draft(
    question_index: usize,
    language: String,
    code: String,
    db: State<'_, Database>,
) -> AppResult<()> {
    let Some((pack_id, _, _)) = db.get_active_pack()? else {
        return Ok(());
    };
    db.save_code_draft(&pack_id, question_index, &language, &code)
}

#[tauri::command]
pub fn reset_code_draft(
    question_index: usize,
    language: String,
    db: State<'_, Database>,
) -> AppResult<()> {
    let Some((pack_id, _, _)) = db.get_active_pack()? else {
        return Ok(());
    };
    db.delete_code_draft(&pack_id, question_index, &language)
}

// ============================================================================
// Code Execution (Run Public Examples & Submit Hidden Testcases)
// ============================================================================

#[tauri::command]
pub async fn execute_run_examples(
    question_index: usize,
    language: String,
    code: String,
    db: State<'_, Database>,
) -> AppResult<RunExamplesResponse> {
    let Some((pack_id, _, pack)) = db.get_active_pack()? else {
        return Err(AppError::NotFound("No question pack loaded.".into()));
    };
    let Some(question) = pack.questions.get(question_index).cloned() else {
        return Err(AppError::Validation("Question index out of bounds.".into()));
    };
    let settings = db.get_settings()?;
    // Persist latest code before running
    let _ = db.save_code_draft(&pack_id, question_index, &language, &code);

    let lang = language.clone();
    tokio::task::spawn_blocking(move || run_examples(&lang, &code, &question, &settings))
        .await
        .map_err(|e| AppError::Other(format!("Execution worker error: {e}")))?
}

#[tauri::command]
pub async fn execute_submit_solution(
    question_index: usize,
    language: String,
    code: String,
    db: State<'_, Database>,
    data_dir: State<'_, AppDataDir>,
) -> AppResult<SubmitSolutionResponse> {
    let Some((pack_id, source_path, pack)) = db.get_active_pack()? else {
        return Err(AppError::NotFound("No question pack loaded.".into()));
    };
    let Some(question) = pack.questions.get(question_index).cloned() else {
        return Err(AppError::Validation("Question index out of bounds.".into()));
    };
    let settings = db.get_settings()?;
    let elapsed_ms = db.get_elapsed_ms()?;
    let prev_score = db.get_question_score(&pack_id, question_index)?;
    let _ = db.save_code_draft(&pack_id, question_index, &language, &code);

    let lang_exec = language.clone();
    let q_exec = question.clone();
    let code_exec = code.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        run_hidden_testcases(&lang_exec, &code_exec, &q_exec, &settings)
    })
    .await
    .map_err(|e| AppError::Other(format!("Execution worker error: {e}")))??;

    let bonus_limit_ms = (pack.bonus_time * 60_000.0).round() as i64;

    let total_testcases = outcome.results.len();
    let passed_testcases = outcome.results.iter().filter(|r| r.passed).count();
    let failed_testcases = total_testcases.saturating_sub(passed_testcases);
    let all_passed = total_testcases > 0 && passed_testcases == total_testcases;

    let testcase_points: f64 = outcome.results.iter().map(|r| r.points_earned).sum();
    let question_bonus: f64 = if all_passed { question.bonus_points } else { 0.0 };
    // Deduct negative points if 0 hidden testcases passed (applied once per question via row replacement)
    let negative_applied: f64 = if passed_testcases == 0 {
        question.negatives
    } else {
        0.0
    };

    let prev_first_completed = prev_score
        .as_ref()
        .and_then(|s| s.first_completed_elapsed_ms);

    let first_completed_elapsed_ms = if all_passed {
        Some(prev_first_completed.unwrap_or(elapsed_ms))
    } else {
        prev_first_completed
    };

    let bonus_time_eligible = if all_passed {
        first_completed_elapsed_ms
            .map(|t| t <= bonus_limit_ms)
            .unwrap_or(false)
    } else {
        elapsed_ms <= bonus_limit_ms
    };

    let time_bonus: f64 = if all_passed && bonus_time_eligible {
        pack.bonus_points
    } else {
        0.0
    };

    let effective_score = testcase_points + question_bonus + time_bonus - negative_applied;
    let previous_question_score = prev_score.as_ref().map(|s| s.effective_score).unwrap_or(0.0);
    let score_delta = effective_score - previous_question_score;
    let attempts = prev_score.as_ref().map(|s| s.attempts + 1).unwrap_or(1);

    let status = if all_passed {
        "completed".to_string()
    } else if passed_testcases > 0 {
        "partial".to_string()
    } else {
        "attempted".to_string()
    };

    let new_score_row = QuestionScoreState {
        question_index,
        status: status.clone(),
        testcase_points,
        question_bonus,
        time_bonus,
        negative_applied,
        effective_score,
        passed_testcases,
        total_testcases,
        attempts,
        first_completed_elapsed_ms,
        last_submitted_at: None,
    };

    let submitted_at = db.record_submission(
        &pack_id,
        &new_score_row,
        &language,
        outcome.compile_error.as_deref(),
        outcome.total_runtime_ms,
    )?;

    let updated_state = db.get_quiz_state()?;

    let _ = log_submission(
        &data_dir.0,
        &pack_id,
        &source_path,
        &pack,
        &question,
        &new_score_row,
        &language,
        &outcome.results,
        previous_question_score,
        updated_state.total_points,
        elapsed_ms,
        bonus_time_eligible,
        outcome.total_runtime_ms,
        outcome.compile_error.as_deref(),
        outcome.runtime_error.as_deref(),
    );

    Ok(SubmitSolutionResponse {
        language,
        compiled: outcome.compiled,
        compile_error: outcome.compile_error,
        runtime_error: outcome.runtime_error,
        total_testcases,
        passed_testcases,
        failed_testcases,
        results: outcome.results,
        testcase_points,
        question_bonus,
        negative_applied,
        time_bonus,
        total_question_score: effective_score,
        previous_question_score,
        score_delta,
        new_total_points: updated_state.total_points,
        status,
        total_runtime_ms: outcome.total_runtime_ms,
        bonus_time_eligible,
        submitted_at,
    })
}

#[tauri::command]
pub fn get_submission_history(
    question_index: Option<usize>,
    db: State<'_, Database>,
) -> AppResult<Vec<SubmissionHistoryItem>> {
    let Some((pack_id, _, _)) = db.get_active_pack()? else {
        return Ok(vec![]);
    };
    db.get_submission_history(&pack_id, question_index)
}

// ============================================================================
// Authentication & Locked Settings
// ============================================================================

#[tauri::command]
pub fn unlock_settings(
    username: String,
    password: String,
    db: State<'_, Database>,
    auth: State<'_, AuthSession>,
) -> AppResult<bool> {
    if let Some(stored_hash) = db.get_password_hash(username.trim())? {
        if verify_password(&password, &stored_hash) {
            auth.set_unlocked(true);
            return Ok(true);
        }
    }
    Ok(false)
}

#[tauri::command]
pub fn lock_settings(auth: State<'_, AuthSession>) {
    auth.set_unlocked(false);
}

#[tauri::command]
pub fn is_settings_unlocked(auth: State<'_, AuthSession>) -> bool {
    auth.is_unlocked()
}

#[tauri::command]
pub fn get_app_settings(db: State<'_, Database>) -> AppResult<AppSettings> {
    db.get_settings()
}

#[tauri::command]
pub fn update_app_settings(
    app: AppHandle,
    settings: AppSettings,
    db: State<'_, Database>,
    auth: State<'_, AuthSession>,
    lock_state: State<'_, WindowLockState>,
) -> AppResult<AppSettings> {
    auth.require_unlocked()?;
    let previous = db.get_settings()?;
    let mut sanitized = settings;
    sanitized.theme = match sanitized.theme.as_str() {
        "dark" => "tokyo-night".to_string(),
        "light" => "github-light".to_string(),
        "obsidian"
        | "catppuccin-mocha"
        | "ayu-dark"
        | "github-dark"
        | "tokyo-night"
        | "one-dark"
        | "dracula"
        | "gruvbox-dark"
        | "github-light"
        | "catppuccin-latte" => sanitized.theme,
        _ => "tokyo-night".to_string(),
    };
    sanitized.font_size = sanitized.font_size.clamp(10, 28);
    sanitized.tab_size = sanitized.tab_size.clamp(2, 8);
    if sanitized.method_name.trim().is_empty()
        || !sanitized
            .method_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        sanitized.method_name = "solve".to_string();
    }
    db.save_settings(&sanitized)?;

    if sanitized.fullscreen_locked != previous.fullscreen_locked {
        if let Some(window) = app.get_webview_window("main") {
            apply_fullscreen_lock(&app, &window, &lock_state, sanitized.fullscreen_locked);
        }
    }

    Ok(sanitized)
}

// ============================================================================
// Admin Actions (require authenticated settings session)
// ============================================================================

#[tauri::command]
pub fn reset_quiz_timer(
    db: State<'_, Database>,
    auth: State<'_, AuthSession>,
    data_dir: State<'_, AppDataDir>,
) -> AppResult<QuizState> {
    auth.require_unlocked()?;
    db.reset_quiz_timer()?;
    if let Some((pack_id, source_path, pack)) = db.get_active_pack()? {
        let _ = log_pack_event(
            &data_dir.0,
            &pack_id,
            &source_path,
            &pack,
            "RESET QUIZ TIMER",
            "Quiz timer was reset to 00:00:00.",
        );
    }
    db.get_quiz_state()
}

#[tauri::command]
pub fn reset_points(
    db: State<'_, Database>,
    auth: State<'_, AuthSession>,
    data_dir: State<'_, AppDataDir>,
) -> AppResult<QuizState> {
    auth.require_unlocked()?;
    if let Some((pack_id, source_path, pack)) = db.get_active_pack()? {
        db.reset_points(&pack_id)?;
        let _ = log_pack_event(
            &data_dir.0,
            &pack_id,
            &source_path,
            &pack,
            "RESET POINTS",
            "All question scores and manual point adjustments were cleared.",
        );
    }
    db.get_quiz_state()
}

#[tauri::command]
pub fn reset_all_progress(
    db: State<'_, Database>,
    auth: State<'_, AuthSession>,
    data_dir: State<'_, AppDataDir>,
) -> AppResult<QuizState> {
    auth.require_unlocked()?;
    if let Some((pack_id, source_path, pack)) = db.get_active_pack()? {
        db.reset_progress(&pack_id)?;
        let _ = log_pack_event(
            &data_dir.0,
            &pack_id,
            &source_path,
            &pack,
            "RESET QUESTION PROGRESS",
            "All saved code drafts, question scores, and submission history in DB were reset.",
        );
    }
    db.get_quiz_state()
}

#[tauri::command]
pub fn reset_entire_quiz(
    db: State<'_, Database>,
    auth: State<'_, AuthSession>,
    data_dir: State<'_, AppDataDir>,
) -> AppResult<QuizState> {
    auth.require_unlocked()?;
    if let Some((pack_id, source_path, pack)) = db.get_active_pack()? {
        db.reset_entire_quiz(&pack_id)?;
        let _ = log_pack_event(
            &data_dir.0,
            &pack_id,
            &source_path,
            &pack,
            "RESET ENTIRE QUIZ",
            "Quiz timer, code drafts, scores, and manual adjustments were reset.",
        );
    }
    db.get_quiz_state()
}

#[tauri::command]
pub fn add_manual_points_adjustment(
    delta: f64,
    reason: String,
    db: State<'_, Database>,
    auth: State<'_, AuthSession>,
    data_dir: State<'_, AppDataDir>,
) -> AppResult<QuizState> {
    auth.require_unlocked()?;
    if !delta.is_finite() || delta == 0.0 {
        return Err(AppError::Validation("Adjustment must be a non-zero number.".into()));
    }
    if reason.trim().is_empty() {
        return Err(AppError::Validation("Please provide a reason for the adjustment.".into()));
    }
    let Some((pack_id, source_path, pack)) = db.get_active_pack()? else {
        return Err(AppError::NotFound("No active question pack.".into()));
    };
    db.add_manual_adjustment(&pack_id, delta, &reason)?;
    let state = db.get_quiz_state()?;
    let _ = log_manual_adjustment(
        &data_dir.0,
        &pack_id,
        &source_path,
        &pack,
        delta,
        reason.trim(),
        state.total_points,
    );
    Ok(state)
}

#[tauri::command]
pub fn get_pack_log_path(
    db: State<'_, Database>,
    data_dir: State<'_, AppDataDir>,
) -> AppResult<Option<String>> {
    let Some((pack_id, source_path, pack)) = db.get_active_pack()? else {
        return Ok(None);
    };
    let path = ensure_pack_log_header(&data_dir.0, &pack_id, &source_path, &pack)?;
    Ok(Some(path.to_string_lossy().to_string()))
}

#[tauri::command]
pub fn open_pack_log_file(
    app: AppHandle,
    db: State<'_, Database>,
    data_dir: State<'_, AppDataDir>,
) -> AppResult<String> {
    let Some((pack_id, source_path, pack)) = db.get_active_pack()? else {
        return Err(AppError::NotFound("No active question pack.".into()));
    };
    let path = ensure_pack_log_header(&data_dir.0, &pack_id, &source_path, &pack)?;
    let path_str = path.to_string_lossy().to_string();
    app.opener()
        .open_path(&path_str, None::<&str>)
        .map_err(|e| AppError::Other(format!("Could not open log file: {e}")))?;
    Ok(path_str)
}

#[tauri::command]
pub fn get_manual_adjustments(db: State<'_, Database>) -> AppResult<Vec<ManualAdjustment>> {
    let Some((pack_id, _, _)) = db.get_active_pack()? else {
        return Ok(vec![]);
    };
    db.get_manual_adjustments(&pack_id)
}

#[tauri::command]
pub fn clear_cached_exec_files(auth: State<'_, AuthSession>) -> AppResult<u64> {
    auth.require_unlocked()?;
    clear_exec_cache()
}

// ============================================================================
// Runtime & Dependency Management
// ============================================================================

#[tauri::command]
pub async fn detect_dependencies(db: State<'_, Database>) -> AppResult<DependencyReport> {
    let settings = db.get_settings()?;
    tokio::task::spawn_blocking(move || detect_all(&settings))
        .await
        .map_err(|e| AppError::Other(format!("Detection error: {e}")))
}

#[tauri::command]
pub async fn get_installer_plan(dependency: String) -> AppResult<InstallerPlan> {
    build_installer_plan(&dependency).await
}

#[tauri::command]
pub async fn download_dependency_installer(
    app: AppHandle,
    plan: InstallerPlan,
) -> AppResult<DownloadResult> {
    download_installer(&app, &plan).await
}

#[tauri::command]
pub fn launch_dependency_installer(file_path: String) -> AppResult<()> {
    launch_installer(&file_path)
}

// ============================================================================
// Application Updates (GitHub Releases)
// ============================================================================

#[tauri::command]
pub async fn check_for_app_updates() -> AppResult<crate::updater::UpdateCheckResult> {
    crate::updater::check_for_updates().await
}

#[tauri::command]
pub async fn download_app_update(
    app: AppHandle,
    download_url: String,
    filename: String,
    expected_sha256: Option<String>,
    size_bytes: Option<u64>,
) -> AppResult<crate::updater::UpdateDownloadResult> {
    crate::updater::download_update(
        &app,
        &download_url,
        &filename,
        expected_sha256.as_deref(),
        size_bytes,
    )
    .await
}

#[tauri::command]
pub fn launch_app_update(file_path: String) -> AppResult<()> {
    crate::updater::launch_update_installer(&file_path)
}
