use serde::{Deserialize, Serialize};
use serde_json::Value;

// ============================================================================
// Raw Question Pack Schema (STRICTLY BACKEND-ONLY — never send testcases over IPC)
// ============================================================================

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RawQuestionPack {
    pub name: String,
    pub bonus_time: f64,
    pub bonus_points: f64,
    pub questions: Vec<RawQuestion>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
pub enum Difficulty {
    Easy,
    #[default]
    Medium,
    Hard,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RawQuestion {
    pub question: String,
    #[serde(default)]
    pub difficulty: Difficulty,
    pub description: String,
    pub class_name: String,
    pub return_type: String,
    pub inputs: Vec<InputParam>,
    pub examples: Vec<PublicExample>,
    pub testcases: Vec<HiddenTestcase>,
    pub bonus_points: f64,
    pub negatives: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputParam {
    pub data_type: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicExample {
    pub input: Vec<Value>,
    pub output: Value,
    #[serde(default)]
    pub explanation: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HiddenTestcase {
    pub input: Vec<Value>,
    pub output: Value,
    pub points: f64,
}

// ============================================================================
// Public DTOs (safe to send across Tauri IPC to the React frontend)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicQuestion {
    pub index: usize,
    pub question: String,
    pub difficulty: Difficulty,
    pub description: String,
    pub class_name: String,
    pub return_type: String,
    pub inputs: Vec<InputParam>,
    pub examples: Vec<PublicExample>,
    pub hidden_testcase_count: usize,
    pub max_testcase_points: f64,
    pub bonus_points: f64,
    pub negatives: f64,
}

impl PublicQuestion {
    pub fn from_raw(index: usize, q: &RawQuestion) -> Self {
        let max_testcase_points = q.testcases.iter().map(|t| t.points).sum();
        Self {
            index,
            question: q.question.clone(),
            difficulty: q.difficulty,
            description: q.description.clone(),
            class_name: q.class_name.clone(),
            return_type: q.return_type.clone(),
            inputs: q.inputs.clone(),
            examples: q.examples.clone(),
            hidden_testcase_count: q.testcases.len(),
            max_testcase_points,
            bonus_points: q.bonus_points,
            negatives: q.negatives,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionScoreState {
    pub question_index: usize,
    pub status: String, // "not_attempted" | "attempted" | "partial" | "completed"
    pub testcase_points: f64,
    pub question_bonus: f64,
    pub time_bonus: f64,
    pub negative_applied: f64,
    pub effective_score: f64,
    pub passed_testcases: usize,
    pub total_testcases: usize,
    pub attempts: i64,
    pub first_completed_elapsed_ms: Option<i64>,
    pub last_submitted_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizState {
    pub has_pack: bool,
    pub pack_id: Option<String>,
    pub source_path: Option<String>,
    pub name: String,
    pub bonus_time_minutes: f64,
    pub bonus_points_per_question: f64,
    pub questions: Vec<PublicQuestion>,
    pub question_scores: Vec<QuestionScoreState>,
    pub current_question_index: usize,
    pub selected_language: String,
    pub quiz_started: bool,
    pub quiz_started_at_ms: i64,
    pub server_now_ms: i64,
    pub elapsed_ms: i64,
    pub bonus_remaining_ms: i64,
    pub bonus_expired: bool,
    pub total_question_points: f64,
    pub total_manual_points: f64,
    pub total_points: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationErrorItem {
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPackResponse {
    pub ok: bool,
    pub errors: Vec<ValidationErrorItem>,
    pub state: Option<QuizState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExampleRunResult {
    pub index: usize,
    pub input: Vec<Value>,
    pub expected: Value,
    pub actual: Value,
    pub actual_raw: String,
    pub passed: bool,
    pub runtime_ms: u64,
    pub stdout: String,
    pub stderr: String,
    pub error: Option<String>,
    pub timed_out: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunExamplesResponse {
    pub language: String,
    pub compiled: bool,
    pub compile_error: Option<String>,
    pub results: Vec<ExampleRunResult>,
    pub all_passed: bool,
    pub total_runtime_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HiddenTestcaseSummaryItem {
    pub index: usize,
    pub passed: bool,
    pub runtime_ms: u64,
    pub points_earned: f64,
    pub max_points: f64,
    pub error_type: Option<String>,
    #[serde(skip_serializing)]
    pub error_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitSolutionResponse {
    pub language: String,
    pub compiled: bool,
    pub compile_error: Option<String>,
    pub runtime_error: Option<String>,
    pub total_testcases: usize,
    pub passed_testcases: usize,
    pub failed_testcases: usize,
    pub results: Vec<HiddenTestcaseSummaryItem>,
    pub testcase_points: f64,
    pub question_bonus: f64,
    pub negative_applied: f64,
    pub time_bonus: f64,
    pub total_question_score: f64,
    pub previous_question_score: f64,
    pub score_delta: f64,
    pub new_total_points: f64,
    pub status: String,
    pub total_runtime_ms: u64,
    pub bonus_time_eligible: bool,
    pub submitted_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmissionHistoryItem {
    pub id: i64,
    pub question_index: usize,
    pub language: String,
    pub passed_testcases: usize,
    pub total_testcases: usize,
    pub testcase_points: f64,
    pub question_bonus: f64,
    pub time_bonus: f64,
    pub negative_applied: f64,
    pub effective_score: f64,
    pub status: String,
    pub compile_error: Option<String>,
    pub runtime_ms: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualAdjustment {
    pub id: i64,
    pub delta: f64,
    pub reason: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: String,
    pub autocomplete: bool,
    pub auto_format: bool,
    pub font_size: u32,
    pub tab_size: u32,
    pub word_wrap: bool,
    pub minimap: bool,
    pub fullscreen_locked: bool,
    pub startup_fullscreen: bool,
    pub confirm_before_reset: bool,
    pub method_name: String,
    pub custom_java_path: String,
    pub custom_javac_path: String,
    pub custom_python_path: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "tokyo-night".to_string(),
            autocomplete: true,
            auto_format: true,
            font_size: 14,
            tab_size: 4,
            word_wrap: false,
            minimap: false,
            fullscreen_locked: false,
            startup_fullscreen: false,
            confirm_before_reset: true,
            method_name: "solve".to_string(),
            custom_java_path: String::new(),
            custom_javac_path: String::new(),
            custom_python_path: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyInfo {
    pub id: String,
    pub name: String,
    pub installed: bool,
    pub compatible: bool,
    pub version: Option<String>,
    pub path: Option<String>,
    pub required_version: String,
    pub recommended_version: String,
    pub is_custom_path: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyReport {
    pub os: String,
    pub arch: String,
    pub java_jre: DependencyInfo,
    pub java_jdk: DependencyInfo,
    pub python: DependencyInfo,
    pub java_ready: bool,
    pub python_ready: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallerPlan {
    pub dependency: String,
    pub display_name: String,
    pub version: String,
    pub filename: String,
    pub download_url: String,
    pub official_page_url: String,
    pub sha256: Option<String>,
    pub size_bytes: Option<u64>,
    pub can_auto_download: bool,
    pub manual_instructions: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadResult {
    pub file_path: String,
    pub verified_sha256: Option<bool>,
    pub computed_sha256: String,
    pub expected_sha256: Option<String>,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgressPayload {
    pub dependency: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<f64>,
    pub stage: String,
    pub message: String,
}
