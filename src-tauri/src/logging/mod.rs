use chrono::{Local, Utc};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::AppResult;
use crate::models::{
    HiddenTestcaseSummaryItem, QuestionScoreState, RawQuestion, RawQuestionPack,
};

/// Returns the logs directory inside the app's data directory.
pub fn logs_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("logs")
}

/// Computes a deterministic, human-readable `.log` file path for a specific JSON pack.
pub fn pack_log_path(data_dir: &Path, pack_id: &str, pack_name: &str) -> PathBuf {
    let mut slug = String::new();
    let mut prev_dash = false;
    for c in pack_name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
        if slug.len() >= 40 {
            break;
        }
    }
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "quiz-pack" } else { slug };
    let short_id: String = pack_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect();
    let filename = format!("{slug}-{short_id}.log");
    logs_dir(data_dir).join(filename)
}

fn now_stamp() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S %:z").to_string()
}

fn format_hms(ms: i64) -> String {
    let total = (ms / 1000).max(0);
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

fn format_pts(val: f64) -> String {
    if (val - val.round()).abs() < 1e-9 {
        format!("{}", val.round() as i64)
    } else {
        format!("{val:.2}")
    }
}

fn append_text(path: &Path, content: &str) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(content.as_bytes())?;
    file.flush()?;
    Ok(())
}

/// Ensures the pack's log file exists and starts with a readable summary header.
pub fn ensure_pack_log_header(
    data_dir: &Path,
    pack_id: &str,
    source_path: &str,
    pack: &RawQuestionPack,
) -> AppResult<PathBuf> {
    let path = pack_log_path(data_dir, pack_id, &pack.name);
    if !path.exists() {
        let mut header = String::new();
        header.push_str("========================================================================\n");
        header.push_str("VEXEL Assessment Submission Log\n");
        header.push_str("========================================================================\n");
        header.push_str(&format!("Quiz Name     : {}\n", pack.name));
        header.push_str(&format!("Pack ID       : {pack_id}\n"));
        header.push_str(&format!("Source JSON   : {source_path}\n"));
        header.push_str(&format!(
            "Bonus Window  : {} min (+{} pts/question within window)\n",
            format_pts(pack.bonus_time),
            format_pts(pack.bonus_points)
        ));
        header.push_str(&format!("Questions     : {}\n", pack.questions.len()));
        for (i, q) in pack.questions.iter().enumerate() {
            let max_tc: f64 = q.testcases.iter().map(|t| t.points).sum();
            header.push_str(&format!(
                "  {}. [{:?}] {} ({} hidden testcases, {} pts + {} bonus, -{} penalty)\n",
                i + 1,
                q.difficulty,
                q.question,
                q.testcases.len(),
                format_pts(max_tc),
                format_pts(q.bonus_points),
                format_pts(q.negatives)
            ));
        }
        header.push_str(&format!("Log Created   : {}\n", now_stamp()));
        header.push_str("========================================================================\n\n");
        append_text(&path, &header)?;
    }
    Ok(path)
}

#[allow(clippy::too_many_arguments)]
pub fn log_pack_event(
    data_dir: &Path,
    pack_id: &str,
    source_path: &str,
    pack: &RawQuestionPack,
    event: &str,
    detail: &str,
) -> AppResult<PathBuf> {
    let path = ensure_pack_log_header(data_dir, pack_id, source_path, pack)?;
    let entry = format!(
        "[{}] {}\n  {}\n------------------------------------------------------------------------\n\n",
        now_stamp(),
        event,
        detail
    );
    append_text(&path, &entry)?;
    Ok(path)
}

#[allow(clippy::too_many_arguments)]
pub fn log_submission(
    data_dir: &Path,
    pack_id: &str,
    source_path: &str,
    pack: &RawQuestionPack,
    question: &RawQuestion,
    score: &QuestionScoreState,
    language: &str,
    results: &[HiddenTestcaseSummaryItem],
    previous_score: f64,
    new_total_points: f64,
    elapsed_ms: i64,
    bonus_time_eligible: bool,
    total_runtime_ms: u64,
    compile_error: Option<&str>,
    runtime_error: Option<&str>,
) -> AppResult<PathBuf> {
    let path = ensure_pack_log_header(data_dir, pack_id, source_path, pack)?;

    let lang_label = if language == "java" { "Java" } else { "Python" };
    let status_label = match score.status.as_str() {
        "completed" => "ACCEPTED",
        "partial" => "PARTIAL",
        _ if compile_error.is_some() => "COMPILATION ERROR",
        _ => "FAILED",
    };
    let failed_count = score.total_testcases.saturating_sub(score.passed_testcases);
    let delta = score.effective_score - previous_score;
    let delta_sign = if delta >= 0.0 { "+" } else { "" };
    let bonus_status = if bonus_time_eligible { "active" } else { "expired" };

    let mut entry = String::new();
    entry.push_str(&format!(
        "[{}] SUBMISSION (Attempt #{})\n",
        now_stamp(),
        score.attempts
    ));
    entry.push_str(&format!(
        "  Question     : #{} — {} [{:?}]\n",
        score.question_index + 1,
        question.question,
        question.difficulty
    ));
    entry.push_str(&format!("  Language     : {lang_label}\n"));
    entry.push_str(&format!(
        "  Result       : {status_label} ({}/{} passed, {failed_count} failed)\n",
        score.passed_testcases, score.total_testcases
    ));
    entry.push_str(&format!("  Runtime      : {total_runtime_ms} ms\n"));
    entry.push_str(&format!(
        "  Score        : Testcases +{} | Q-Bonus +{} | Time-Bonus +{} | Penalty -{} => {} pts ({delta_sign}{}, Total: {} pts)\n",
        format_pts(score.testcase_points),
        format_pts(score.question_bonus),
        format_pts(score.time_bonus),
        format_pts(score.negative_applied),
        format_pts(score.effective_score),
        format_pts(delta),
        format_pts(new_total_points),
    ));
    entry.push_str(&format!(
        "  Elapsed Time : {} (Bonus window: {bonus_status})\n",
        format_hms(elapsed_ms)
    ));
    entry.push_str(&format!(
        "  UTC Stamp    : {}\n",
        Utc::now().to_rfc3339()
    ));

    if let Some(ce) = compile_error {
        entry.push_str("  Compilation Error:\n");
        for line in ce.lines().take(20) {
            entry.push_str(&format!("    {line}\n"));
        }
    } else if let Some(re) = runtime_error {
        entry.push_str("  First Runtime Error:\n");
        for line in re.lines().take(12) {
            entry.push_str(&format!("    {line}\n"));
        }
    }

    entry.push_str("  Testcases (hidden values intentionally omitted for security):\n");
    for tc in results {
        if tc.passed {
            entry.push_str(&format!(
                "    - Test #{}: PASSED ({}/{} pts, {} ms)\n",
                tc.index + 1,
                format_pts(tc.points_earned),
                format_pts(tc.max_points),
                tc.runtime_ms
            ));
        } else {
            let reason = tc
                .error_reason
                .as_deref()
                .unwrap_or("Failed without additional details.");
            entry.push_str(&format!(
                "    - Test #{}: FAILED ({}/{} pts, {} ms) — {reason}\n",
                tc.index + 1,
                format_pts(tc.points_earned),
                format_pts(tc.max_points),
                tc.runtime_ms
            ));
        }
    }
    entry.push_str("------------------------------------------------------------------------\n\n");

    append_text(&path, &entry)?;
    Ok(path)
}

#[allow(clippy::too_many_arguments)]
pub fn log_manual_adjustment(
    data_dir: &Path,
    pack_id: &str,
    source_path: &str,
    pack: &RawQuestionPack,
    delta: f64,
    reason: &str,
    new_total_points: f64,
) -> AppResult<PathBuf> {
    let path = ensure_pack_log_header(data_dir, pack_id, source_path, pack)?;
    let sign = if delta >= 0.0 { "+" } else { "" };
    let entry = format!(
        "[{}] MANUAL POINTS ADJUSTMENT\n  Delta        : {sign}{} pts\n  Reason       : {reason}\n  New Total    : {} pts\n------------------------------------------------------------------------\n\n",
        now_stamp(),
        format_pts(delta),
        format_pts(new_total_points)
    );
    append_text(&path, &entry)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validation::validate_pack_json;

    #[test]
    fn writes_readable_pack_log_with_failure_reasons_and_no_hidden_values() {
        let dir = std::env::temp_dir().join(format!("vexel-log-test-{}", uuid::Uuid::new_v4()));
        let raw_json = r#"{
            "name": "Log Test Pack",
            "bonusTime": 30,
            "bonusPoints": 5,
            "questions": [{
                "question": "Secret Math",
                "difficulty": "Hard",
                "description": "d",
                "className": "Solution",
                "returnType": "int",
                "inputs": [{ "dataType": "int", "name": "x" }],
                "examples": [],
                "testcases": [
                    { "input": [99999], "output": 424242, "points": 10 },
                    { "input": [0], "output": 777777, "points": 15 }
                ],
                "bonusPoints": 5,
                "negatives": 2
            }]
        }"#;
        let pack = validate_pack_json(raw_json).unwrap();
        let score = QuestionScoreState {
            question_index: 0,
            status: "partial".into(),
            testcase_points: 10.0,
            question_bonus: 0.0,
            time_bonus: 0.0,
            negative_applied: 0.0,
            effective_score: 10.0,
            passed_testcases: 1,
            total_testcases: 2,
            attempts: 1,
            first_completed_elapsed_ms: None,
            last_submitted_at: None,
        };
        let results = vec![
            HiddenTestcaseSummaryItem {
                index: 0,
                passed: true,
                runtime_ms: 12,
                points_earned: 10.0,
                max_points: 10.0,
                error_type: None,
                error_reason: None,
            },
            HiddenTestcaseSummaryItem {
                index: 1,
                passed: false,
                runtime_ms: 5001,
                points_earned: 0.0,
                max_points: 15.0,
                error_type: Some("timeout".into()),
                error_reason: Some("Time limit exceeded (>5000 ms).".into()),
            },
        ];

        let log_path = log_submission(
            &dir,
            "pack-12345678-abcd",
            "/tmp/quiz.json",
            &pack,
            &pack.questions[0],
            &score,
            "python",
            &results,
            0.0,
            10.0,
            65_000,
            true,
            5013,
            None,
            None,
        )
        .unwrap();

        let text = fs::read_to_string(&log_path).unwrap();
        assert!(text.contains("Log Test Pack"));
        assert!(text.contains("Secret Math [Hard]"));
        assert!(text.contains("Test #1: PASSED"));
        assert!(text.contains("Test #2: FAILED"));
        assert!(text.contains("Time limit exceeded (>5000 ms)."));
        // Verify hidden inputs & expected outputs NEVER appear in the log file
        assert!(!text.contains("99999"));
        assert!(!text.contains("424242"));
        assert!(!text.contains("777777"));

        let _ = fs::remove_dir_all(&dir);
    }
}
