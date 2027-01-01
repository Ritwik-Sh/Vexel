use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::Mutex;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::{
    AppSettings, ManualAdjustment, PublicQuestion, QuestionScoreState, QuizState, RawQuestionPack,
    SubmissionHistoryItem,
};
use crate::security::{hash_password, DEFAULT_USERS};

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(db_path: &Path) -> AppResult<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init_schema()?;
        db.seed_defaults()?;
        Ok(db)
    }

    fn init_schema(&self) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS auth_credentials (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                username TEXT NOT NULL,
                password_hash TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS auth_users (
                username TEXT PRIMARY KEY,
                password_hash TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS quiz_packs (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                source_path TEXT NOT NULL,
                raw_json TEXT NOT NULL,
                imported_at TEXT NOT NULL,
                is_active INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS quiz_meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS code_drafts (
                pack_id TEXT NOT NULL,
                question_index INTEGER NOT NULL,
                language TEXT NOT NULL,
                code TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                PRIMARY KEY (pack_id, question_index, language)
            );

            CREATE TABLE IF NOT EXISTS question_scores (
                pack_id TEXT NOT NULL,
                question_index INTEGER NOT NULL,
                status TEXT NOT NULL,
                testcase_points REAL NOT NULL DEFAULT 0,
                question_bonus REAL NOT NULL DEFAULT 0,
                time_bonus REAL NOT NULL DEFAULT 0,
                negative_applied REAL NOT NULL DEFAULT 0,
                effective_score REAL NOT NULL DEFAULT 0,
                passed_testcases INTEGER NOT NULL DEFAULT 0,
                total_testcases INTEGER NOT NULL DEFAULT 0,
                attempts INTEGER NOT NULL DEFAULT 0,
                first_completed_elapsed_ms INTEGER,
                last_submitted_at TEXT,
                PRIMARY KEY (pack_id, question_index)
            );

            CREATE TABLE IF NOT EXISTS submissions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                pack_id TEXT NOT NULL,
                question_index INTEGER NOT NULL,
                language TEXT NOT NULL,
                passed_testcases INTEGER NOT NULL,
                total_testcases INTEGER NOT NULL,
                testcase_points REAL NOT NULL,
                question_bonus REAL NOT NULL,
                time_bonus REAL NOT NULL,
                negative_applied REAL NOT NULL,
                effective_score REAL NOT NULL,
                status TEXT NOT NULL,
                compile_error TEXT,
                runtime_ms INTEGER NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS manual_adjustments (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                pack_id TEXT NOT NULL,
                delta REAL NOT NULL,
                reason TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            "#,
        )?;
        Ok(())
    }

    fn seed_defaults(&self) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        let now = Utc::now().to_rfc3339();

        // Migrate any existing single-row auth_credentials entry into auth_users cleanly
        let legacy: Option<(String, String)> = conn
            .query_row(
                "SELECT username, password_hash FROM auth_credentials WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((u, h)) = legacy {
            conn.execute(
                "INSERT OR IGNORE INTO auth_users (username, password_hash, updated_at) VALUES (?1, ?2, ?3)",
                params![u, h, now],
            )?;
        }

        // Seed all default users as salted Argon2id hashes if not already present
        for (username, password) in DEFAULT_USERS {
            let exists: Option<String> = conn
                .query_row(
                    "SELECT username FROM auth_users WHERE username = ?1",
                    params![username],
                    |r| r.get(0),
                )
                .optional()?;
            if exists.is_none() {
                let hash = hash_password(password)?;
                conn.execute(
                    "INSERT INTO auth_users (username, password_hash, updated_at) VALUES (?1, ?2, ?3)",
                    params![username, hash, now],
                )?;
            }
        }

        let settings_exists: Option<String> = conn
            .query_row("SELECT value FROM settings WHERE key = 'app_settings'", [], |r| r.get(0))
            .optional()?;
        if settings_exists.is_none() {
            let json = serde_json::to_string(&AppSettings::default())?;
            conn.execute(
                "INSERT INTO settings (key, value) VALUES ('app_settings', ?1)",
                params![json],
            )?;
        }
        Ok(())
    }

    // ------------------------------------------------------------------------
    // Authentication
    // ------------------------------------------------------------------------

    pub fn get_password_hash(&self, username: &str) -> AppResult<Option<String>> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        conn.query_row(
            "SELECT password_hash FROM auth_users WHERE username = ?1",
            params![username],
            |r| r.get(0),
        )
        .optional()
        .map_err(AppError::from)
    }

    // ------------------------------------------------------------------------
    // Settings
    // ------------------------------------------------------------------------

    pub fn get_settings(&self) -> AppResult<AppSettings> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        let raw: Option<String> = conn
            .query_row("SELECT value FROM settings WHERE key = 'app_settings'", [], |r| r.get(0))
            .optional()?;
        match raw {
            Some(s) => Ok(serde_json::from_str(&s).unwrap_or_default()),
            None => Ok(AppSettings::default()),
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        let json = serde_json::to_string(settings)?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES ('app_settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )?;
        Ok(())
    }

    // ------------------------------------------------------------------------
    // Quiz Pack & Quiz Meta
    // ------------------------------------------------------------------------

    pub fn import_active_pack(
        &self,
        source_path: &str,
        raw_json: &str,
        pack: &RawQuestionPack,
        reset_progress: bool,
    ) -> AppResult<String> {
        self.import_active_pack_inner(source_path, raw_json, pack, reset_progress, false)
    }

    pub fn reload_active_pack(
        &self,
        source_path: &str,
        raw_json: &str,
        pack: &RawQuestionPack,
    ) -> AppResult<String> {
        self.import_active_pack_inner(source_path, raw_json, pack, false, true)
    }

    fn import_active_pack_inner(
        &self,
        source_path: &str,
        raw_json: &str,
        pack: &RawQuestionPack,
        reset_progress: bool,
        is_reload: bool,
    ) -> AppResult<String> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        let now_str = Utc::now().to_rfc3339();
        let now_ms = Utc::now().timestamp_millis();

        // Check if reloading the exact same file path without resetting
        let existing_id: Option<String> = conn
            .query_row(
                "SELECT id FROM quiz_packs WHERE source_path = ?1 ORDER BY imported_at DESC LIMIT 1",
                params![source_path],
                |r| r.get(0),
            )
            .optional()?;

        let pack_id = if !reset_progress {
            if let Some(id) = existing_id {
                conn.execute("UPDATE quiz_packs SET is_active = 0", [])?;
                conn.execute(
                    "UPDATE quiz_packs SET name = ?1, raw_json = ?2, imported_at = ?3, is_active = 1 WHERE id = ?4",
                    params![pack.name, raw_json, now_str, id],
                )?;
                if !is_reload {
                    // Freshly selecting a pack always shows the Start Quiz screen until started.
                    Self::set_meta_conn(&conn, "quiz_started", "false")?;
                    Self::set_meta_conn(&conn, "timer_accumulated_ms", "0")?;
                    Self::delete_meta_conn(&conn, "timer_session_started_ms")?;
                    Self::set_meta_conn(&conn, "quiz_started_at_ms", &now_ms.to_string())?;
                }
                id
            } else {
                let id = Uuid::new_v4().to_string();
                conn.execute("UPDATE quiz_packs SET is_active = 0", [])?;
                conn.execute(
                    "INSERT INTO quiz_packs (id, name, source_path, raw_json, imported_at, is_active) VALUES (?1, ?2, ?3, ?4, ?5, 1)",
                    params![id, pack.name, source_path, raw_json, now_str],
                )?;
                Self::set_meta_conn(&conn, "quiz_started", "false")?;
                Self::set_meta_conn(&conn, "timer_accumulated_ms", "0")?;
                Self::delete_meta_conn(&conn, "timer_session_started_ms")?;
                Self::set_meta_conn(&conn, "quiz_started_at_ms", &now_ms.to_string())?;
                Self::set_meta_conn(&conn, "current_question_index", "0")?;
                id
            }
        } else {
            let id = existing_id.unwrap_or_else(|| Uuid::new_v4().to_string());
            conn.execute("UPDATE quiz_packs SET is_active = 0", [])?;
            conn.execute(
                "INSERT INTO quiz_packs (id, name, source_path, raw_json, imported_at, is_active)
                 VALUES (?1, ?2, ?3, ?4, ?5, 1)
                 ON CONFLICT(id) DO UPDATE SET name = excluded.name, raw_json = excluded.raw_json, imported_at = excluded.imported_at, is_active = 1",
                params![id, pack.name, source_path, raw_json, now_str],
            )?;
            conn.execute("DELETE FROM code_drafts WHERE pack_id = ?1", params![id])?;
            conn.execute("DELETE FROM question_scores WHERE pack_id = ?1", params![id])?;
            conn.execute("DELETE FROM submissions WHERE pack_id = ?1", params![id])?;
            conn.execute("DELETE FROM manual_adjustments WHERE pack_id = ?1", params![id])?;
            Self::set_meta_conn(&conn, "quiz_started", "false")?;
            Self::set_meta_conn(&conn, "timer_accumulated_ms", "0")?;
            Self::delete_meta_conn(&conn, "timer_session_started_ms")?;
            Self::set_meta_conn(&conn, "quiz_started_at_ms", &now_ms.to_string())?;
            Self::set_meta_conn(&conn, "current_question_index", "0")?;
            id
        };

        Self::set_meta_conn(&conn, "active_pack_id", &pack_id)?;
        if Self::get_meta_conn(&conn, "quiz_started_at_ms")?.is_none() {
            Self::set_meta_conn(&conn, "quiz_started_at_ms", &now_ms.to_string())?;
        }
        if Self::get_meta_conn(&conn, "selected_language")?.is_none() {
            Self::set_meta_conn(&conn, "selected_language", "java")?;
        }
        if Self::get_meta_conn(&conn, "current_question_index")?.is_none() {
            Self::set_meta_conn(&conn, "current_question_index", "0")?;
        }

        // Clamp current question index to valid bounds
        let cur_idx: usize = Self::get_meta_conn(&conn, "current_question_index")?
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        if cur_idx >= pack.questions.len() {
            Self::set_meta_conn(&conn, "current_question_index", "0")?;
        }

        Ok(pack_id)
    }

    pub fn get_active_pack(&self) -> AppResult<Option<(String, String, RawQuestionPack)>> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        let row: Option<(String, String, String)> = conn
            .query_row(
                "SELECT id, source_path, raw_json FROM quiz_packs WHERE is_active = 1 LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        match row {
            Some((id, source_path, raw_json)) => {
                let pack: RawQuestionPack = serde_json::from_str(&raw_json)?;
                Ok(Some((id, source_path, pack)))
            }
            None => Ok(None),
        }
    }

    pub fn get_quiz_state(&self) -> AppResult<QuizState> {
        let now_ms = Utc::now().timestamp_millis();
        let active = self.get_active_pack()?;
        let Some((pack_id, source_path, pack)) = active else {
            return Ok(QuizState {
                has_pack: false,
                pack_id: None,
                source_path: None,
                name: String::new(),
                bonus_time_minutes: 0.0,
                bonus_points_per_question: 0.0,
                questions: vec![],
                question_scores: vec![],
                current_question_index: 0,
                selected_language: self.get_selected_language().unwrap_or_else(|_| "java".into()),
                quiz_started: false,
                quiz_started_at_ms: now_ms,
                server_now_ms: now_ms,
                elapsed_ms: 0,
                bonus_remaining_ms: 0,
                bonus_expired: false,
                total_question_points: 0.0,
                total_manual_points: 0.0,
                total_points: 0.0,
            });
        };

        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        let started_ms: i64 = Self::get_meta_conn(&conn, "quiz_started_at_ms")?
            .and_then(|s| s.parse().ok())
            .unwrap_or(now_ms);
        let quiz_started = Self::is_quiz_started_conn(&conn)?;
        let cur_idx: usize = Self::get_meta_conn(&conn, "current_question_index")?
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
            .min(pack.questions.len().saturating_sub(1));
        let lang = Self::get_meta_conn(&conn, "selected_language")?
            .unwrap_or_else(|| "java".to_string());

        let elapsed_ms = if quiz_started {
            Self::compute_elapsed_ms_conn(&conn, now_ms)?
        } else {
            0
        };
        let bonus_limit_ms = (pack.bonus_time * 60_000.0).round() as i64;
        let bonus_remaining_ms = (bonus_limit_ms - elapsed_ms).max(0);
        let bonus_expired = quiz_started && elapsed_ms >= bonus_limit_ms;

        let mut scores: Vec<QuestionScoreState> = Vec::with_capacity(pack.questions.len());
        let mut total_question_points = 0.0;

        for (i, q) in pack.questions.iter().enumerate() {
            let row: Option<QuestionScoreState> = conn
                .query_row(
                    r#"SELECT question_index, status, testcase_points, question_bonus, time_bonus,
                              negative_applied, effective_score, passed_testcases, total_testcases,
                              attempts, first_completed_elapsed_ms, last_submitted_at
                       FROM question_scores WHERE pack_id = ?1 AND question_index = ?2"#,
                    params![pack_id, i as i64],
                    |r| {
                        Ok(QuestionScoreState {
                            question_index: r.get::<_, i64>(0)? as usize,
                            status: r.get(1)?,
                            testcase_points: r.get(2)?,
                            question_bonus: r.get(3)?,
                            time_bonus: r.get(4)?,
                            negative_applied: r.get(5)?,
                            effective_score: r.get(6)?,
                            passed_testcases: r.get::<_, i64>(7)? as usize,
                            total_testcases: r.get::<_, i64>(8)? as usize,
                            attempts: r.get(9)?,
                            first_completed_elapsed_ms: r.get(10)?,
                            last_submitted_at: r.get(11)?,
                        })
                    },
                )
                .optional()?;

            let state = row.unwrap_or(QuestionScoreState {
                question_index: i,
                status: "not_attempted".to_string(),
                testcase_points: 0.0,
                question_bonus: 0.0,
                time_bonus: 0.0,
                negative_applied: 0.0,
                effective_score: 0.0,
                passed_testcases: 0,
                total_testcases: q.testcases.len(),
                attempts: 0,
                first_completed_elapsed_ms: None,
                last_submitted_at: None,
            });
            total_question_points += state.effective_score;
            scores.push(state);
        }

        let total_manual_points: f64 = conn
            .query_row(
                "SELECT COALESCE(SUM(delta), 0) FROM manual_adjustments WHERE pack_id = ?1",
                params![pack_id],
                |r| r.get(0),
            )
            .unwrap_or(0.0);

        let public_questions = pack
            .questions
            .iter()
            .enumerate()
            .map(|(i, q)| PublicQuestion::from_raw(i, q))
            .collect();

        Ok(QuizState {
            has_pack: true,
            pack_id: Some(pack_id),
            source_path: Some(source_path),
            name: pack.name,
            bonus_time_minutes: pack.bonus_time,
            bonus_points_per_question: pack.bonus_points,
            questions: public_questions,
            question_scores: scores,
            current_question_index: cur_idx,
            selected_language: lang,
            quiz_started,
            quiz_started_at_ms: started_ms,
            server_now_ms: now_ms,
            elapsed_ms,
            bonus_remaining_ms,
            bonus_expired,
            total_question_points,
            total_manual_points,
            total_points: total_question_points + total_manual_points,
        })
    }

    pub fn get_selected_language(&self) -> AppResult<String> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        Ok(Self::get_meta_conn(&conn, "selected_language")?.unwrap_or_else(|| "java".to_string()))
    }

    pub fn set_selected_language(&self, language: &str) -> AppResult<()> {
        if language != "java" && language != "python" {
            return Err(AppError::Validation(format!("Unsupported language: {language}")));
        }
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        Self::set_meta_conn(&conn, "selected_language", language)
    }

    pub fn set_current_question(&self, index: usize) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        Self::set_meta_conn(&conn, "current_question_index", &index.to_string())
    }

    pub fn get_elapsed_ms(&self) -> AppResult<i64> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        if !Self::is_quiz_started_conn(&conn)? {
            return Ok(0);
        }
        let now_ms = Utc::now().timestamp_millis();
        Self::compute_elapsed_ms_conn(&conn, now_ms)
    }

    pub fn start_quiz(&self) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        let now_ms = Utc::now().timestamp_millis();
        Self::set_meta_conn(&conn, "quiz_started", "true")?;
        Self::set_meta_conn(&conn, "quiz_started_at_ms", &now_ms.to_string())?;
        Self::set_meta_conn(&conn, "timer_accumulated_ms", "0")?;
        Self::set_meta_conn(&conn, "timer_session_started_ms", &now_ms.to_string())?;
        Ok(())
    }

    /// Resumes an active quiz's timer when the application opens (time while closed is excluded).
    pub fn resume_timer_session(&self) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        let has_active: Option<String> = conn
            .query_row("SELECT id FROM quiz_packs WHERE is_active = 1 LIMIT 1", [], |r| r.get(0))
            .optional()?;
        if has_active.is_none() {
            return Ok(());
        }
        if Self::is_quiz_started_conn(&conn)? {
            let now_ms = Utc::now().timestamp_millis();
            // Ensure legacy DBs without timer_accumulated_ms start accumulating cleanly from 0
            if Self::get_meta_conn(&conn, "timer_accumulated_ms")?.is_none() {
                Self::set_meta_conn(&conn, "timer_accumulated_ms", "0")?;
            }
            Self::set_meta_conn(&conn, "timer_session_started_ms", &now_ms.to_string())?;
        }
        Ok(())
    }

    /// Flushes elapsed session time and pauses the timer when the application closes.
    pub fn pause_timer_session(&self) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        if !Self::is_quiz_started_conn(&conn)? {
            Self::delete_meta_conn(&conn, "timer_session_started_ms")?;
            return Ok(());
        }
        let now_ms = Utc::now().timestamp_millis();
        let elapsed = Self::compute_elapsed_ms_conn(&conn, now_ms)?;
        Self::set_meta_conn(&conn, "timer_accumulated_ms", &elapsed.to_string())?;
        Self::delete_meta_conn(&conn, "timer_session_started_ms")?;
        Ok(())
    }

    /// Periodically persists accumulated elapsed time without pausing (guards against hard crashes).
    pub fn checkpoint_timer_session(&self) -> AppResult<i64> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        if !Self::is_quiz_started_conn(&conn)? {
            return Ok(0);
        }
        let now_ms = Utc::now().timestamp_millis();
        let elapsed = Self::compute_elapsed_ms_conn(&conn, now_ms)?;
        Self::set_meta_conn(&conn, "timer_accumulated_ms", &elapsed.to_string())?;
        Self::set_meta_conn(&conn, "timer_session_started_ms", &now_ms.to_string())?;
        Ok(elapsed)
    }

    pub fn reset_quiz_timer(&self) -> AppResult<i64> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        let now_ms = Utc::now().timestamp_millis();
        Self::set_meta_conn(&conn, "quiz_started_at_ms", &now_ms.to_string())?;
        Self::set_meta_conn(&conn, "timer_accumulated_ms", "0")?;
        if Self::is_quiz_started_conn(&conn)? {
            Self::set_meta_conn(&conn, "timer_session_started_ms", &now_ms.to_string())?;
        } else {
            Self::delete_meta_conn(&conn, "timer_session_started_ms")?;
        }
        Ok(now_ms)
    }

    // ------------------------------------------------------------------------
    // Code Drafts (Autosave)
    // ------------------------------------------------------------------------

    pub fn get_code_draft(&self, pack_id: &str, question_index: usize, language: &str) -> AppResult<Option<String>> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        conn.query_row(
            "SELECT code FROM code_drafts WHERE pack_id = ?1 AND question_index = ?2 AND language = ?3",
            params![pack_id, question_index as i64, language],
            |r| r.get(0),
        )
        .optional()
        .map_err(AppError::from)
    }

    pub fn save_code_draft(
        &self,
        pack_id: &str,
        question_index: usize,
        language: &str,
        code: &str,
    ) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            r#"INSERT INTO code_drafts (pack_id, question_index, language, code, updated_at)
               VALUES (?1, ?2, ?3, ?4, ?5)
               ON CONFLICT(pack_id, question_index, language)
               DO UPDATE SET code = excluded.code, updated_at = excluded.updated_at"#,
            params![pack_id, question_index as i64, language, code, now],
        )?;
        Ok(())
    }

    pub fn delete_code_draft(&self, pack_id: &str, question_index: usize, language: &str) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        conn.execute(
            "DELETE FROM code_drafts WHERE pack_id = ?1 AND question_index = ?2 AND language = ?3",
            params![pack_id, question_index as i64, language],
        )?;
        Ok(())
    }

    // ------------------------------------------------------------------------
    // Scoring & Submissions
    // ------------------------------------------------------------------------

    pub fn get_question_score(&self, pack_id: &str, question_index: usize) -> AppResult<Option<QuestionScoreState>> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        conn.query_row(
            r#"SELECT question_index, status, testcase_points, question_bonus, time_bonus,
                      negative_applied, effective_score, passed_testcases, total_testcases,
                      attempts, first_completed_elapsed_ms, last_submitted_at
               FROM question_scores WHERE pack_id = ?1 AND question_index = ?2"#,
            params![pack_id, question_index as i64],
            |r| {
                Ok(QuestionScoreState {
                    question_index: r.get::<_, i64>(0)? as usize,
                    status: r.get(1)?,
                    testcase_points: r.get(2)?,
                    question_bonus: r.get(3)?,
                    time_bonus: r.get(4)?,
                    negative_applied: r.get(5)?,
                    effective_score: r.get(6)?,
                    passed_testcases: r.get::<_, i64>(7)? as usize,
                    total_testcases: r.get::<_, i64>(8)? as usize,
                    attempts: r.get(9)?,
                    first_completed_elapsed_ms: r.get(10)?,
                    last_submitted_at: r.get(11)?,
                })
            },
        )
        .optional()
        .map_err(AppError::from)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_submission(
        &self,
        pack_id: &str,
        score: &QuestionScoreState,
        language: &str,
        compile_error: Option<&str>,
        runtime_ms: u64,
    ) -> AppResult<String> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        let now = Utc::now().to_rfc3339();

        conn.execute(
            r#"INSERT INTO question_scores (
                pack_id, question_index, status, testcase_points, question_bonus, time_bonus,
                negative_applied, effective_score, passed_testcases, total_testcases, attempts,
                first_completed_elapsed_ms, last_submitted_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
            ON CONFLICT(pack_id, question_index) DO UPDATE SET
                status = excluded.status,
                testcase_points = excluded.testcase_points,
                question_bonus = excluded.question_bonus,
                time_bonus = excluded.time_bonus,
                negative_applied = excluded.negative_applied,
                effective_score = excluded.effective_score,
                passed_testcases = excluded.passed_testcases,
                total_testcases = excluded.total_testcases,
                attempts = excluded.attempts,
                first_completed_elapsed_ms = excluded.first_completed_elapsed_ms,
                last_submitted_at = excluded.last_submitted_at"#,
            params![
                pack_id,
                score.question_index as i64,
                score.status,
                score.testcase_points,
                score.question_bonus,
                score.time_bonus,
                score.negative_applied,
                score.effective_score,
                score.passed_testcases as i64,
                score.total_testcases as i64,
                score.attempts,
                score.first_completed_elapsed_ms,
                now,
            ],
        )?;

        conn.execute(
            r#"INSERT INTO submissions (
                pack_id, question_index, language, passed_testcases, total_testcases,
                testcase_points, question_bonus, time_bonus, negative_applied, effective_score,
                status, compile_error, runtime_ms, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)"#,
            params![
                pack_id,
                score.question_index as i64,
                language,
                score.passed_testcases as i64,
                score.total_testcases as i64,
                score.testcase_points,
                score.question_bonus,
                score.time_bonus,
                score.negative_applied,
                score.effective_score,
                score.status,
                compile_error,
                runtime_ms as i64,
                now,
            ],
        )?;

        Ok(now)
    }

    pub fn get_submission_history(
        &self,
        pack_id: &str,
        question_index: Option<usize>,
    ) -> AppResult<Vec<SubmissionHistoryItem>> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        let mut items = Vec::new();
        if let Some(q_idx) = question_index {
            let mut stmt = conn.prepare(
                r#"SELECT id, question_index, language, passed_testcases, total_testcases,
                          testcase_points, question_bonus, time_bonus, negative_applied,
                          effective_score, status, compile_error, runtime_ms, created_at
                   FROM submissions WHERE pack_id = ?1 AND question_index = ?2
                   ORDER BY id DESC LIMIT 50"#,
            )?;
            let rows = stmt.query_map(params![pack_id, q_idx as i64], Self::map_submission)?;
            for row in rows {
                items.push(row?);
            }
        } else {
            let mut stmt = conn.prepare(
                r#"SELECT id, question_index, language, passed_testcases, total_testcases,
                          testcase_points, question_bonus, time_bonus, negative_applied,
                          effective_score, status, compile_error, runtime_ms, created_at
                   FROM submissions WHERE pack_id = ?1
                   ORDER BY id DESC LIMIT 100"#,
            )?;
            let rows = stmt.query_map(params![pack_id], Self::map_submission)?;
            for row in rows {
                items.push(row?);
            }
        }
        Ok(items)
    }

    fn map_submission(r: &rusqlite::Row<'_>) -> rusqlite::Result<SubmissionHistoryItem> {
        Ok(SubmissionHistoryItem {
            id: r.get(0)?,
            question_index: r.get::<_, i64>(1)? as usize,
            language: r.get(2)?,
            passed_testcases: r.get::<_, i64>(3)? as usize,
            total_testcases: r.get::<_, i64>(4)? as usize,
            testcase_points: r.get(5)?,
            question_bonus: r.get(6)?,
            time_bonus: r.get(7)?,
            negative_applied: r.get(8)?,
            effective_score: r.get(9)?,
            status: r.get(10)?,
            compile_error: r.get(11)?,
            runtime_ms: r.get::<_, i64>(12)? as u64,
            created_at: r.get(13)?,
        })
    }

    // ------------------------------------------------------------------------
    // Manual Points Adjustments
    // ------------------------------------------------------------------------

    pub fn add_manual_adjustment(&self, pack_id: &str, delta: f64, reason: &str) -> AppResult<ManualAdjustment> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO manual_adjustments (pack_id, delta, reason, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![pack_id, delta, reason.trim(), now],
        )?;
        let id = conn.last_insert_rowid();
        Ok(ManualAdjustment {
            id,
            delta,
            reason: reason.trim().to_string(),
            created_at: now,
        })
    }

    pub fn get_manual_adjustments(&self, pack_id: &str) -> AppResult<Vec<ManualAdjustment>> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        let mut stmt = conn.prepare(
            "SELECT id, delta, reason, created_at FROM manual_adjustments WHERE pack_id = ?1 ORDER BY id DESC",
        )?;
        let rows = stmt.query_map(params![pack_id], |r| {
            Ok(ManualAdjustment {
                id: r.get(0)?,
                delta: r.get(1)?,
                reason: r.get(2)?,
                created_at: r.get(3)?,
            })
        })?;
        let mut list = Vec::new();
        for row in rows {
            list.push(row?);
        }
        Ok(list)
    }

    // ------------------------------------------------------------------------
    // Resets
    // ------------------------------------------------------------------------

    pub fn reset_points(&self, pack_id: &str) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        conn.execute("DELETE FROM question_scores WHERE pack_id = ?1", params![pack_id])?;
        conn.execute("DELETE FROM manual_adjustments WHERE pack_id = ?1", params![pack_id])?;
        Ok(())
    }

    pub fn reset_progress(&self, pack_id: &str) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        conn.execute("DELETE FROM code_drafts WHERE pack_id = ?1", params![pack_id])?;
        conn.execute("DELETE FROM question_scores WHERE pack_id = ?1", params![pack_id])?;
        conn.execute("DELETE FROM submissions WHERE pack_id = ?1", params![pack_id])?;
        Ok(())
    }

    pub fn reset_entire_quiz(&self, pack_id: &str) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::Other("DB lock poisoned".into()))?;
        let now_ms = Utc::now().timestamp_millis();
        conn.execute("DELETE FROM code_drafts WHERE pack_id = ?1", params![pack_id])?;
        conn.execute("DELETE FROM question_scores WHERE pack_id = ?1", params![pack_id])?;
        conn.execute("DELETE FROM submissions WHERE pack_id = ?1", params![pack_id])?;
        conn.execute("DELETE FROM manual_adjustments WHERE pack_id = ?1", params![pack_id])?;
        Self::set_meta_conn(&conn, "quiz_started", "false")?;
        Self::set_meta_conn(&conn, "timer_accumulated_ms", "0")?;
        Self::delete_meta_conn(&conn, "timer_session_started_ms")?;
        Self::set_meta_conn(&conn, "quiz_started_at_ms", &now_ms.to_string())?;
        Self::set_meta_conn(&conn, "current_question_index", "0")?;
        Ok(())
    }

    // ------------------------------------------------------------------------
    // Helpers
    // ------------------------------------------------------------------------

    fn is_quiz_started_conn(conn: &Connection) -> AppResult<bool> {
        match Self::get_meta_conn(conn, "quiz_started")? {
            Some(v) => Ok(v == "true"),
            // Legacy DB compatibility: if quiz_started_at_ms already exists, assume started.
            None => Ok(Self::get_meta_conn(conn, "quiz_started_at_ms")?.is_some()),
        }
    }

    fn compute_elapsed_ms_conn(conn: &Connection, now_ms: i64) -> AppResult<i64> {
        let accumulated: i64 = Self::get_meta_conn(conn, "timer_accumulated_ms")?
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
            .max(0);
        let session_delta: i64 = Self::get_meta_conn(conn, "timer_session_started_ms")?
            .and_then(|s| s.parse().ok())
            .map(|start: i64| (now_ms - start).max(0))
            .unwrap_or(0);
        Ok(accumulated + session_delta)
    }

    fn delete_meta_conn(conn: &Connection, key: &str) -> AppResult<()> {
        conn.execute("DELETE FROM quiz_meta WHERE key = ?1", params![key])?;
        Ok(())
    }

    fn get_meta_conn(conn: &Connection, key: &str) -> AppResult<Option<String>> {
        conn.query_row("SELECT value FROM quiz_meta WHERE key = ?1", params![key], |r| r.get(0))
            .optional()
            .map_err(AppError::from)
    }

    fn set_meta_conn(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
        conn.execute(
            "INSERT INTO quiz_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Difficulty;
    use crate::validation::validate_pack_json;

    #[test]
    fn persists_difficulty_and_defaults_legacy_packs_without_migration() {
        let dir = std::env::temp_dir().join(format!("vexel-db-test-{}", Uuid::new_v4()));
        let db_path = dir.join("vexel.db");
        let db = Database::open(&db_path).unwrap();

        let modern_json = r#"{
            "name": "Modern Pack",
            "bonusTime": 30,
            "bonusPoints": 5,
            "questions": [
                { "question": "Q1", "difficulty": "Easy", "description": "d", "className": "Solution", "returnType": "int", "inputs": [], "examples": [], "testcases": [{ "input": [], "output": 1, "points": 10 }], "bonusPoints": 0, "negatives": 0 },
                { "question": "Q2", "difficulty": "Medium", "description": "d", "className": "Solution", "returnType": "int", "inputs": [], "examples": [], "testcases": [{ "input": [], "output": 2, "points": 10 }], "bonusPoints": 0, "negatives": 0 },
                { "question": "Q3", "difficulty": "Hard", "description": "d", "className": "Solution", "returnType": "int", "inputs": [], "examples": [], "testcases": [{ "input": [], "output": 3, "points": 10 }], "bonusPoints": 0, "negatives": 0 }
            ]
        }"#;
        let modern_pack = validate_pack_json(modern_json).unwrap();
        db.import_active_pack("/tmp/modern.json", modern_json, &modern_pack, false).unwrap();

        // Simulate app restart by reopening the same SQLite file
        drop(db);
        let db_reopened = Database::open(&db_path).unwrap();
        let state = db_reopened.get_quiz_state().unwrap();
        assert_eq!(state.questions[0].difficulty, Difficulty::Easy);
        assert_eq!(state.questions[1].difficulty, Difficulty::Medium);
        assert_eq!(state.questions[2].difficulty, Difficulty::Hard);

        // Legacy JSON pack without difficulty defaults to Medium without breaking state
        let legacy_json = r#"{
            "name": "Legacy Pack",
            "bonusTime": 20,
            "bonusPoints": 3,
            "questions": [
                { "question": "Old Q", "description": "d", "className": "Solution", "returnType": "int", "inputs": [], "examples": [], "testcases": [{ "input": [], "output": 1, "points": 5 }], "bonusPoints": 2, "negatives": 1 }
            ]
        }"#;
        let legacy_pack = validate_pack_json(legacy_json).unwrap();
        db_reopened.import_active_pack("/tmp/legacy.json", legacy_json, &legacy_pack, false).unwrap();
        let legacy_state = db_reopened.get_quiz_state().unwrap();
        assert_eq!(legacy_state.questions[0].difficulty, Difficulty::Medium);
        // Newly imported packs must NOT auto-start until Start Quiz is clicked.
        assert!(!legacy_state.quiz_started);
        assert_eq!(legacy_state.elapsed_ms, 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn timer_pauses_when_app_closes_and_resumes_on_reopen() {
        let dir = std::env::temp_dir().join(format!("vexel-timer-test-{}", Uuid::new_v4()));
        let db_path = dir.join("vexel.db");
        let db = Database::open(&db_path).unwrap();

        let pack_json = r#"{
            "name": "Timer Pack",
            "bonusTime": 10,
            "bonusPoints": 5,
            "questions": [
                { "question": "Q1", "difficulty": "Easy", "description": "d", "className": "Solution", "returnType": "int", "inputs": [], "examples": [], "testcases": [{ "input": [], "output": 1, "points": 10 }], "bonusPoints": 0, "negatives": 0 }
            ]
        }"#;
        let pack = validate_pack_json(pack_json).unwrap();
        db.import_active_pack("/tmp/timer.json", pack_json, &pack, false).unwrap();

        // Not started yet => elapsed stays 0
        assert!(!db.get_quiz_state().unwrap().quiz_started);
        assert_eq!(db.get_elapsed_ms().unwrap(), 0);

        // Start quiz, wait briefly, then pause (simulating app close)
        db.start_quiz().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(80));
        db.pause_timer_session().unwrap();
        let paused_elapsed = db.get_elapsed_ms().unwrap();
        assert!(paused_elapsed >= 60);

        // Wait while app is "closed" => elapsed must NOT increase
        std::thread::sleep(std::time::Duration::from_millis(120));
        assert_eq!(db.get_elapsed_ms().unwrap(), paused_elapsed);

        // Resume (simulating reopen) => continues from paused_elapsed
        db.resume_timer_session().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(60));
        let resumed_elapsed = db.get_elapsed_ms().unwrap();
        assert!(resumed_elapsed > paused_elapsed);

        // Restart quiz => returns to not-started state with 0 elapsed
        let (pack_id, _, _) = db.get_active_pack().unwrap().unwrap();
        db.reset_entire_quiz(&pack_id).unwrap();
        assert!(!db.get_quiz_state().unwrap().quiz_started);
        assert_eq!(db.get_elapsed_ms().unwrap(), 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn seeds_both_default_settings_users() {
        let dir = std::env::temp_dir().join(format!("vexel-auth-test-{}", Uuid::new_v4()));
        let db_path = dir.join("vexel.db");
        let db = Database::open(&db_path).unwrap();

        let ritwik_hash = db.get_password_hash("Ritwik").unwrap().unwrap();
        assert!(crate::security::verify_password("Ritwik0", &ritwik_hash));
        assert!(!crate::security::verify_password("12345678", &ritwik_hash));

        let user_hash = db.get_password_hash("User").unwrap().unwrap();
        assert!(crate::security::verify_password("12345678", &user_hash));
        assert!(!crate::security::verify_password("Ritwik0", &user_hash));

        assert!(db.get_password_hash("Unknown").unwrap().is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
