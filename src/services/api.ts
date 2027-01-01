import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  DependencyReport,
  DownloadResult,
  ImportPackResponse,
  InstallerPlan,
  Language,
  ManualAdjustment,
  QuizState,
  RunExamplesResponse,
  SubmissionHistoryItem,
  SubmitSolutionResponse,
} from "../types";

export const api = {
  getQuizState: () => invoke<QuizState>("get_quiz_state"),

  importQuestionPack: (filePath: string, resetProgress = false) =>
    invoke<ImportPackResponse>("import_question_pack", {
      filePath,
      resetProgress,
    }),

  reloadQuestionPack: () => invoke<ImportPackResponse>("reload_question_pack"),

  setCurrentQuestion: (index: number) =>
    invoke<void>("set_current_question", { index }),

  setSelectedLanguage: (language: Language) =>
    invoke<void>("set_selected_language", { language }),

  startQuiz: () => invoke<QuizState>("start_quiz"),

  checkpointTimer: () => invoke<number>("checkpoint_timer"),

  getCodeDraft: (questionIndex: number, language: Language) =>
    invoke<string | null>("get_code_draft", { questionIndex, language }),

  saveCodeDraft: (questionIndex: number, language: Language, code: string) =>
    invoke<void>("save_code_draft", { questionIndex, language, code }),

  resetCodeDraft: (questionIndex: number, language: Language) =>
    invoke<void>("reset_code_draft", { questionIndex, language }),

  runExamples: (questionIndex: number, language: Language, code: string) =>
    invoke<RunExamplesResponse>("execute_run_examples", {
      questionIndex,
      language,
      code,
    }),

  submitSolution: (questionIndex: number, language: Language, code: string) =>
    invoke<SubmitSolutionResponse>("execute_submit_solution", {
      questionIndex,
      language,
      code,
    }),

  getSubmissionHistory: (questionIndex?: number) =>
    invoke<SubmissionHistoryItem[]>("get_submission_history", {
      questionIndex: questionIndex ?? null,
    }),

  unlockSettings: (username: string, password: string) =>
    invoke<boolean>("unlock_settings", { username, password }),

  lockSettings: () => invoke<void>("lock_settings"),

  isSettingsUnlocked: () => invoke<boolean>("is_settings_unlocked"),

  getAppSettings: () => invoke<AppSettings>("get_app_settings"),

  updateAppSettings: (settings: AppSettings) =>
    invoke<AppSettings>("update_app_settings", { settings }),

  resetQuizTimer: () => invoke<QuizState>("reset_quiz_timer"),

  resetPoints: () => invoke<QuizState>("reset_points"),

  resetAllProgress: () => invoke<QuizState>("reset_all_progress"),

  resetEntireQuiz: () => invoke<QuizState>("reset_entire_quiz"),

  addManualPointsAdjustment: (delta: number, reason: string) =>
    invoke<QuizState>("add_manual_points_adjustment", { delta, reason }),

  getManualAdjustments: () =>
    invoke<ManualAdjustment[]>("get_manual_adjustments"),

  clearCachedExecFiles: () => invoke<number>("clear_cached_exec_files"),

  detectDependencies: () => invoke<DependencyReport>("detect_dependencies"),

  getInstallerPlan: (dependency: "java" | "python") =>
    invoke<InstallerPlan>("get_installer_plan", { dependency }),

  downloadDependencyInstaller: (plan: InstallerPlan) =>
    invoke<DownloadResult>("download_dependency_installer", { plan }),

  launchDependencyInstaller: (filePath: string) =>
    invoke<void>("launch_dependency_installer", { filePath }),

  getPackLogPath: () => invoke<string | null>("get_pack_log_path"),

  openPackLogFile: () => invoke<string>("open_pack_log_file"),

  checkForAppUpdates: () =>
    invoke<import("../types").UpdateCheckResult>("check_for_app_updates"),

  downloadAppUpdate: (params: {
    downloadUrl: string;
    filename: string;
    expectedSha256: string | null;
    sizeBytes: number | null;
  }) => invoke<import("../types").UpdateDownloadResult>("download_app_update", params),

  launchAppUpdate: (filePath: string) =>
    invoke<void>("launch_app_update", { filePath }),
};
