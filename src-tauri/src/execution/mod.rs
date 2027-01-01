use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
#[cfg(target_os = "macos")]
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessesToUpdate, System};
use uuid::Uuid;

use crate::dependencies::detect_all;
use crate::error::{AppError, AppResult};
use crate::models::{
    AppSettings, ExampleRunResult, HiddenTestcaseSummaryItem, RawQuestion, RunExamplesResponse,
};
use crate::validation::normalize_type;

const COMPILE_TIMEOUT_MS: u64 = 15_000;
const TESTCASE_TIMEOUT_MS: u64 = 5_000;
const MAX_OUTPUT_BYTES: usize = 512 * 1024;
const MAX_MEMORY_BYTES: u64 = 384 * 1024 * 1024; // 384 MB RSS ceiling (Java runs with -Xmx256m)
const FLOAT_EPSILON: f64 = 1e-6;

/// Root directory for ephemeral execution sandboxes.
pub fn exec_cache_root() -> PathBuf {
    std::env::temp_dir().join("vexel-exec-cache")
}

/// Clears any leftover cached temporary execution files.
pub fn clear_exec_cache() -> AppResult<u64> {
    let root = exec_cache_root();
    if !root.exists() {
        return Ok(0);
    }
    let mut removed: u64 = 0;
    for entry in std::fs::read_dir(&root)? {
        if let Ok(e) = entry {
            let p = e.path();
            let res = if p.is_dir() {
                std::fs::remove_dir_all(&p)
            } else {
                std::fs::remove_file(&p)
            };
            if res.is_ok() {
                removed += 1;
            }
        }
    }
    Ok(removed)
}

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new() -> AppResult<Self> {
        let root = exec_cache_root();
        std::fs::create_dir_all(&root)?;
        let dir = root.join(Uuid::new_v4().to_string());
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// ============================================================================
// Type-Aware Output Comparison
// ============================================================================

pub fn values_equal(expected: &Value, actual: &Value) -> bool {
    match (expected, actual) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Number(a), Value::Number(b)) => {
            if let (Some(ai), Some(bi)) = (a.as_i64(), b.as_i64()) {
                return ai == bi;
            }
            if let (Some(au), Some(bu)) = (a.as_u64(), b.as_u64()) {
                return au == bu;
            }
            match (a.as_f64(), b.as_f64()) {
                (Some(af), Some(bf)) if af.is_finite() && bf.is_finite() => {
                    let scale = af.abs().max(bf.abs()).max(1.0);
                    (af - bf).abs() <= FLOAT_EPSILON * scale
                }
                _ => false,
            }
        }
        (Value::String(a), Value::String(b)) => a == b,
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| values_equal(x, y))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| b.get(k).map(|bv| values_equal(v, bv)).unwrap_or(false))
        }
        _ => false,
    }
}

// ============================================================================
// Public Run & Hidden Submit Entry Points
// ============================================================================

#[derive(Debug)]
pub struct HiddenExecutionOutcome {
    pub compiled: bool,
    pub compile_error: Option<String>,
    pub runtime_error: Option<String>,
    pub results: Vec<HiddenTestcaseSummaryItem>,
    pub total_runtime_ms: u64,
}

struct PreparedArtifact {
    _workdir: TempDirGuard,
    language: String,
    java_bin: Option<PathBuf>,
    python_bin: Option<PathBuf>,
    workdir_path: PathBuf,
    sentinel: String,
}

fn prepare_and_compile(
    language: &str,
    code: &str,
    question: &RawQuestion,
    settings: &AppSettings,
) -> Result<PreparedArtifact, (String, String)> {
    let report = detect_all(settings);
    let method_name = if settings.method_name.trim().is_empty() {
        "solve"
    } else {
        settings.method_name.trim()
    };

    let workdir = TempDirGuard::new().map_err(|e| ("io".into(), e.to_string()))?;
    let workdir_path = workdir.path().to_path_buf();
    let sentinel = format!("__VEXEL_RES_{}__", Uuid::new_v4().simple());

    match language {
        "java" => {
            if !report.java_ready {
                return Err((
                    "runtime".into(),
                    "Java JDK/JRE is not installed or configured properly. Open Settings → Runtime & Dependencies to install or configure Java.".into(),
                ));
            }
            let javac_path = PathBuf::from(report.java_jdk.path.unwrap_or_default());
            let java_path = PathBuf::from(report.java_jre.path.unwrap_or_default());

            let user_file = workdir_path.join(format!("{}.java", question.class_name));
            std::fs::write(&user_file, code).map_err(|e| ("io".into(), e.to_string()))?;

            let runner_src = generate_java_runner(question, method_name, &sentinel);
            let runner_file = workdir_path.join("_VexelRunner.java");
            std::fs::write(&runner_file, runner_src).map_err(|e| ("io".into(), e.to_string()))?;

            let mut cmd = Command::new(&javac_path);
            cmd.current_dir(&workdir_path)
                .arg("-encoding")
                .arg("UTF-8")
                .arg("-Xlint:none")
                .arg(&user_file)
                .arg(&runner_file);
            apply_minimal_env(&mut cmd, &workdir_path);
            configure_process_group(&mut cmd);

            let out = run_with_limits(cmd, &[], COMPILE_TIMEOUT_MS, MAX_MEMORY_BYTES * 2)
                .map_err(|e| ("compile".into(), e))?;

            if out.timed_out {
                return Err(("compile".into(), "Java compilation timed out after 15 seconds.".into()));
            }
            if !out.success {
                let msg = clean_error_output(&out.stderr, &out.stdout, &workdir_path);
                return Err(("compile".into(), msg));
            }

            Ok(PreparedArtifact {
                _workdir: workdir,
                language: "java".to_string(),
                java_bin: Some(java_path),
                python_bin: None,
                workdir_path,
                sentinel,
            })
        }
        "python" => {
            if !report.python_ready {
                return Err((
                    "runtime".into(),
                    "Python 3 is not installed or configured properly. Open Settings → Runtime & Dependencies to install or configure Python.".into(),
                ));
            }
            let python_path = PathBuf::from(report.python.path.unwrap_or_default());

            let user_file = workdir_path.join("solution.py");
            std::fs::write(&user_file, code).map_err(|e| ("io".into(), e.to_string()))?;

            // Syntax check via py_compile so compilation errors are caught cleanly upfront
            let mut check_cmd = Command::new(&python_path);
            check_cmd
                .current_dir(&workdir_path)
                .arg("-I")
                .arg("-B")
                .arg("-m")
                .arg("py_compile")
                .arg(&user_file);
            apply_minimal_env(&mut check_cmd, &workdir_path);
            configure_process_group(&mut check_cmd);

            let check_out = run_with_limits(check_cmd, &[], COMPILE_TIMEOUT_MS, MAX_MEMORY_BYTES)
                .map_err(|e| ("compile".into(), e))?;
            if check_out.timed_out {
                return Err(("compile".into(), "Python syntax check timed out.".into()));
            }
            if !check_out.success {
                let msg = clean_error_output(&check_out.stderr, &check_out.stdout, &workdir_path);
                return Err(("compile".into(), msg));
            }

            let runner_src = generate_python_runner(question, method_name, &sentinel);
            let runner_file = workdir_path.join("_vexel_runner.py");
            std::fs::write(&runner_file, runner_src).map_err(|e| ("io".into(), e.to_string()))?;

            Ok(PreparedArtifact {
                _workdir: workdir,
                language: "python".to_string(),
                java_bin: None,
                python_bin: Some(python_path),
                workdir_path,
                sentinel,
            })
        }
        other => Err(("runtime".into(), format!("Unsupported language: {other}"))),
    }
}

struct SingleCaseOutput {
    actual: Value,
    actual_raw: String,
    runtime_ms: u64,
    stdout: String,
    stderr: String,
    error: Option<String>,
    error_type: Option<String>,
    timed_out: bool,
}

fn execute_single_case(artifact: &PreparedArtifact, input_args: &[Value]) -> SingleCaseOutput {
    let payload = serde_json::to_vec(input_args).unwrap_or_else(|_| b"[]".to_vec());

    let (bin, args): (&Path, Vec<String>) = match artifact.language.as_str() {
        "java" => (
            artifact.java_bin.as_deref().unwrap(),
            vec![
                "-Xmx256m".to_string(),
                "-Xss16m".to_string(),
                "-XX:+ExitOnOutOfMemoryError".to_string(),
                "-cp".to_string(),
                artifact.workdir_path.to_string_lossy().to_string(),
                "_VexelRunner".to_string(),
            ],
        ),
        _ => (
            artifact.python_bin.as_deref().unwrap(),
            vec![
                "-I".to_string(),
                "-B".to_string(),
                "-E".to_string(),
                artifact
                    .workdir_path
                    .join("_vexel_runner.py")
                    .to_string_lossy()
                    .to_string(),
            ],
        ),
    };

    let mut cmd = build_sandboxed_command(bin, &args, &artifact.workdir_path);
    apply_minimal_env(&mut cmd, &artifact.workdir_path);
    configure_process_group(&mut cmd);

    let start = Instant::now();
    let res = run_with_limits(cmd, &payload, TESTCASE_TIMEOUT_MS, MAX_MEMORY_BYTES);
    let runtime_ms = start.elapsed().as_millis() as u64;

    let out = match res {
        Ok(o) => o,
        Err(err) => {
            return SingleCaseOutput {
                actual: Value::Null,
                actual_raw: String::new(),
                runtime_ms,
                stdout: String::new(),
                stderr: err.clone(),
                error: Some(err),
                error_type: Some("runtime_error".into()),
                timed_out: false,
            };
        }
    };

    let (user_stdout, sentinel_payload) = extract_sentinel(&out.stdout, &artifact.sentinel);
    let cleaned_stderr = sanitize_paths(&out.stderr, &artifact.workdir_path);

    if out.timed_out {
        return SingleCaseOutput {
            actual: Value::Null,
            actual_raw: String::new(),
            runtime_ms,
            stdout: user_stdout,
            stderr: cleaned_stderr,
            error: Some(format!(
                "Time Limit Exceeded (>{} ms).",
                TESTCASE_TIMEOUT_MS
            )),
            error_type: Some("timeout".into()),
            timed_out: true,
        };
    }

    if out.memory_exceeded {
        return SingleCaseOutput {
            actual: Value::Null,
            actual_raw: String::new(),
            runtime_ms,
            stdout: user_stdout,
            stderr: cleaned_stderr,
            error: Some("Memory Limit Exceeded.".into()),
            error_type: Some("memory_limit".into()),
            timed_out: false,
        };
    }

    if let Some(json_line) = sentinel_payload {
        if let Ok(envelope) = serde_json::from_str::<Value>(&json_line) {
            if envelope.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                let value = envelope.get("value").cloned().unwrap_or(Value::Null);
                let actual_raw = serde_json::to_string(&value).unwrap_or_default();
                let reported_ms = envelope
                    .get("elapsedMs")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(runtime_ms);
                return SingleCaseOutput {
                    actual: value,
                    actual_raw,
                    runtime_ms: reported_ms,
                    stdout: user_stdout,
                    stderr: cleaned_stderr,
                    error: None,
                    error_type: None,
                    timed_out: false,
                };
            }
            let err_msg = envelope
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("Runtime error")
                .to_string();
            return SingleCaseOutput {
                actual: Value::Null,
                actual_raw: String::new(),
                runtime_ms,
                stdout: user_stdout,
                stderr: cleaned_stderr,
                error: Some(sanitize_paths(&err_msg, &artifact.workdir_path)),
                error_type: Some("runtime_error".into()),
                timed_out: false,
            };
        }
    }

    let fallback_err = if !cleaned_stderr.trim().is_empty() {
        cleaned_stderr.clone()
    } else if !out.success {
        "Process terminated unexpectedly without returning a value.".to_string()
    } else {
        "No valid return value received from solution.".to_string()
    };

    SingleCaseOutput {
        actual: Value::Null,
        actual_raw: String::new(),
        runtime_ms,
        stdout: user_stdout,
        stderr: cleaned_stderr,
        error: Some(fallback_err),
        error_type: Some("runtime_error".into()),
        timed_out: false,
    }
}

pub fn run_examples(
    language: &str,
    code: &str,
    question: &RawQuestion,
    settings: &AppSettings,
) -> AppResult<RunExamplesResponse> {
    let artifact = match prepare_and_compile(language, code, question, settings) {
        Ok(a) => a,
        Err((kind, msg)) => {
            if kind == "runtime" {
                return Err(AppError::RuntimeMissing(msg));
            }
            return Ok(RunExamplesResponse {
                language: language.to_string(),
                compiled: false,
                compile_error: Some(msg),
                results: vec![],
                all_passed: false,
                total_runtime_ms: 0,
            });
        }
    };

    let mut results = Vec::with_capacity(question.examples.len());
    let mut all_passed = true;
    let mut total_runtime_ms = 0;

    for (idx, ex) in question.examples.iter().enumerate() {
        let single = execute_single_case(&artifact, &ex.input);
        let passed = single.error.is_none() && values_equal(&ex.output, &single.actual);
        if !passed {
            all_passed = false;
        }
        total_runtime_ms += single.runtime_ms;
        results.push(ExampleRunResult {
            index: idx,
            input: ex.input.clone(),
            expected: ex.output.clone(),
            actual: single.actual,
            actual_raw: single.actual_raw,
            passed,
            runtime_ms: single.runtime_ms,
            stdout: single.stdout,
            stderr: single.stderr,
            error: single.error,
            timed_out: single.timed_out,
        });
    }

    Ok(RunExamplesResponse {
        language: language.to_string(),
        compiled: true,
        compile_error: None,
        results,
        all_passed,
        total_runtime_ms,
    })
}

fn value_type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn summarize_runtime_error(err: &str) -> String {
    let first = err
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("Unexpected runtime error");
    let truncated: String = first.chars().take(160).collect();
    if first.len() > 160 {
        format!("Runtime error: {truncated}…")
    } else {
        format!("Runtime error: {truncated}")
    }
}

fn describe_wrong_answer(expected: &Value, actual: &Value) -> String {
    if !expected.is_null() && actual.is_null() {
        return "Wrong answer — solution returned null/None.".to_string();
    }
    let exp_t = value_type_name(expected);
    let act_t = value_type_name(actual);
    if exp_t != act_t {
        return format!("Wrong answer — returned type '{act_t}', expected '{exp_t}'.");
    }
    if let (Value::Array(ea), Value::Array(aa)) = (expected, actual) {
        if ea.len() != aa.len() {
            return "Wrong answer — returned array length did not match expected length.".to_string();
        }
    }
    "Wrong answer — returned value did not match expected output.".to_string()
}

pub fn run_hidden_testcases(
    language: &str,
    code: &str,
    question: &RawQuestion,
    settings: &AppSettings,
) -> AppResult<HiddenExecutionOutcome> {
    let artifact = match prepare_and_compile(language, code, question, settings) {
        Ok(a) => a,
        Err((kind, msg)) => {
            if kind == "runtime" {
                return Err(AppError::RuntimeMissing(msg));
            }
            let failed_results = question
                .testcases
                .iter()
                .enumerate()
                .map(|(i, tc)| HiddenTestcaseSummaryItem {
                    index: i,
                    passed: false,
                    runtime_ms: 0,
                    points_earned: 0.0,
                    max_points: tc.points,
                    error_type: Some("compile_error".into()),
                    error_reason: Some(
                        "Compilation error — code failed to compile or contained a syntax error."
                            .into(),
                    ),
                })
                .collect();
            return Ok(HiddenExecutionOutcome {
                compiled: false,
                compile_error: Some(msg),
                runtime_error: None,
                results: failed_results,
                total_runtime_ms: 0,
            });
        }
    };

    let mut results = Vec::with_capacity(question.testcases.len());
    let mut total_runtime_ms = 0;
    let mut first_runtime_error: Option<String> = None;

    for (idx, tc) in question.testcases.iter().enumerate() {
        let single = execute_single_case(&artifact, &tc.input);
        let passed = single.error.is_none() && values_equal(&tc.output, &single.actual);
        if first_runtime_error.is_none() {
            if let Some(ref e) = single.error {
                first_runtime_error = Some(e.clone());
            }
        }
        total_runtime_ms += single.runtime_ms;
        // CRITICAL: Never leak hidden testcase inputs, expected outputs, actual outputs, or stdout!
        let (error_type, error_reason) = if passed {
            (None, None)
        } else if let Some(ref et) = single.error_type {
            let reason = match et.as_str() {
                "timeout" => format!(
                    "Time limit exceeded (>{} ms) — possible infinite loop or slow algorithm.",
                    TESTCASE_TIMEOUT_MS
                ),
                "memory_limit" => "Memory limit exceeded (>384 MB).".to_string(),
                _ => summarize_runtime_error(
                    single
                        .error
                        .as_deref()
                        .unwrap_or("Unexpected runtime error."),
                ),
            };
            (Some(et.clone()), Some(reason))
        } else {
            (
                Some("wrong_answer".into()),
                Some(describe_wrong_answer(&tc.output, &single.actual)),
            )
        };
        results.push(HiddenTestcaseSummaryItem {
            index: idx,
            passed,
            runtime_ms: single.runtime_ms,
            points_earned: if passed { tc.points } else { 0.0 },
            max_points: tc.points,
            error_type,
            error_reason,
        });
    }

    Ok(HiddenExecutionOutcome {
        compiled: true,
        compile_error: None,
        runtime_error: first_runtime_error,
        results,
        total_runtime_ms,
    })
}

// ============================================================================
// Process Isolation, Resource Limits & OS Sandboxing
// ============================================================================

struct ProcessOutcome {
    stdout: String,
    stderr: String,
    success: bool,
    timed_out: bool,
    memory_exceeded: bool,
}

fn apply_minimal_env(cmd: &mut Command, workdir: &Path) {
    cmd.env_clear();
    if let Ok(path) = std::env::var("PATH") {
        cmd.env("PATH", path);
    }
    cmd.env("TMPDIR", workdir);
    cmd.env("TEMP", workdir);
    cmd.env("TMP", workdir);
    cmd.env("PYTHONDONTWRITEBYTECODE", "1");
    cmd.env("PYTHONUNBUFFERED", "1");
    #[cfg(target_os = "windows")]
    {
        for k in ["SYSTEMROOT", "WINDIR", "PATHEXT", "COMSPEC"] {
            if let Ok(v) = std::env::var(k) {
                cmd.env(k, v);
            }
        }
    }
}

#[cfg(unix)]
fn configure_process_group(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    unsafe {
        cmd.pre_exec(|| {
            libc::setpgid(0, 0);
            Ok(())
        });
    }
}

#[cfg(windows)]
fn configure_process_group(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x00000200;
    cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
}

fn kill_process_tree(child: &mut Child) {
    let pid = child.id();
    #[cfg(unix)]
    {
        unsafe {
            libc::killpg(pid as i32, libc::SIGKILL);
        }
    }
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(target_os = "macos")]
fn sandbox_exec_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        if !Path::new("/usr/bin/sandbox-exec").exists() {
            return false;
        }
        Command::new("/usr/bin/sandbox-exec")
            .args(["-p", "(version 1)(allow default)", "/usr/bin/true"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    })
}

fn build_sandboxed_command(bin: &Path, args: &[String], workdir: &Path) -> Command {
    #[cfg(target_os = "macos")]
    {
        if sandbox_exec_available() {
            let escaped = workdir.to_string_lossy().replace('"', "\\\"");
            let profile = format!(
                "(version 1)\
                 (allow default)\
                 (deny network*)\
                 (deny file-write* (subpath \"/\"))\
                 (allow file-write* (subpath \"{escaped}\") (literal \"/dev/null\"))"
            );
            let mut cmd = Command::new("/usr/bin/sandbox-exec");
            cmd.current_dir(workdir).arg("-p").arg(profile).arg(bin);
            for a in args {
                cmd.arg(a);
            }
            return cmd;
        }
    }
    let mut cmd = Command::new(bin);
    cmd.current_dir(workdir);
    for a in args {
        cmd.arg(a);
    }
    cmd
}

fn run_with_limits(
    mut cmd: Command,
    stdin_bytes: &[u8],
    timeout_ms: u64,
    max_memory_bytes: u64,
) -> Result<ProcessOutcome, String> {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn process: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(stdin_bytes);
        let _ = stdin.flush();
    }

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let stdout_handle = std::thread::spawn(move || read_bounded(stdout_pipe, MAX_OUTPUT_BYTES));
    let stderr_handle = std::thread::spawn(move || read_bounded(stderr_pipe, MAX_OUTPUT_BYTES));

    let pid = Pid::from_u32(child.id());
    let mut sys = System::new();
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let mut timed_out = false;
    let mut memory_exceeded = false;
    let mut exit_status = None;

    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                exit_status = Some(status);
                break;
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    kill_process_tree(&mut child);
                    break;
                }
                sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
                if let Some(proc_info) = sys.process(pid) {
                    if proc_info.memory() > max_memory_bytes {
                        memory_exceeded = true;
                        kill_process_tree(&mut child);
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => {
                kill_process_tree(&mut child);
                break;
            }
        }
    }

    let stdout = stdout_handle.join().unwrap_or_default();
    let stderr = stderr_handle.join().unwrap_or_default();

    Ok(ProcessOutcome {
        stdout,
        stderr,
        success: exit_status.map(|s| s.success()).unwrap_or(false),
        timed_out,
        memory_exceeded,
    })
}

fn read_bounded<R: Read>(pipe: Option<R>, limit: usize) -> String {
    let Some(mut r) = pipe else {
        return String::new();
    };
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match r.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if buf.len() < limit {
                    let take = n.min(limit - buf.len());
                    buf.extend_from_slice(&chunk[..take]);
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&buf).to_string()
}

fn extract_sentinel(stdout: &str, sentinel: &str) -> (String, Option<String>) {
    let prefix = format!("{sentinel}:");
    let mut user_lines = Vec::new();
    let mut found = None;
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix(&prefix) {
            found = Some(rest.to_string());
        } else {
            user_lines.push(line);
        }
    }
    (user_lines.join("\n"), found)
}

fn sanitize_paths(text: &str, workdir: &Path) -> String {
    let wd = workdir.to_string_lossy();
    let mut cleaned = text.replace(&*wd, "");
    cleaned = cleaned.replace("/\\", "");
    cleaned = cleaned.replace("\\/", "");
    if cleaned.starts_with('/') || cleaned.starts_with('\\') {
        cleaned = cleaned[1..].to_string();
    }
    cleaned.trim().to_string()
}

fn clean_error_output(stderr: &str, stdout: &str, workdir: &Path) -> String {
    let primary = if !stderr.trim().is_empty() {
        stderr
    } else {
        stdout
    };
    sanitize_paths(primary, workdir)
}

// ============================================================================
// Python Runner Harness Generator
// ============================================================================

fn generate_python_runner(question: &RawQuestion, method_name: &str, sentinel: &str) -> String {
    let class_name = json!(question.class_name).to_string();
    let method = json!(method_name).to_string();
    let sent = json!(sentinel).to_string();
    format!(
        r#"import json, sys, time, traceback, socket
from typing import List, Dict, Set, Tuple, Optional, Any

# Defense-in-depth: block outbound sockets inside user execution process
def _vexel_block_network(*args, **kwargs):
    raise PermissionError("Network access is disabled in VEXEL execution sandbox.")

socket.socket = _vexel_block_network
socket.create_connection = _vexel_block_network

SENTINEL = {sent}
CLASS_NAME = {class_name}
METHOD_NAME = {method}

def _emit(payload):
    sys.__stdout__.write(f"{{SENTINEL}}:{{json.dumps(payload, ensure_ascii=False)}}\n")
    sys.__stdout__.flush()

def _normalize(val):
    if isinstance(val, tuple):
        return [_normalize(x) for x in val]
    if isinstance(val, list):
        return [_normalize(x) for x in val]
    if isinstance(val, dict):
        return {{str(k): _normalize(v) for k, v in val.items()}}
    return val

def _main():
    try:
        raw_input = sys.stdin.read()
        args = json.loads(raw_input) if raw_input.strip() else []
    except Exception as exc:
        _emit({{"ok": False, "error": f"Failed to parse input arguments: {{exc}}"}})
        return

    try:
        with open("solution.py", "r", encoding="utf-8") as f:
            source = f.read()
        namespace = {{
            "__name__": "__vexel_solution__",
            "List": List,
            "Dict": Dict,
            "Set": Set,
            "Tuple": Tuple,
            "Optional": Optional,
            "Any": Any,
        }}
        code_obj = compile(source, "solution.py", "exec")
        exec(code_obj, namespace)

        cls = namespace.get(CLASS_NAME)
        if cls is None:
            _emit({{"ok": False, "error": f"Required class '{{CLASS_NAME}}' was not found."}})
            return
        instance = cls()
        fn = getattr(instance, METHOD_NAME, None)
        if fn is None or not callable(fn):
            _emit({{"ok": False, "error": f"Required method '{{METHOD_NAME}}' was not found on class '{{CLASS_NAME}}'."}})
            return

        t0 = time.perf_counter()
        result = fn(*args)
        elapsed_ms = int((time.perf_counter() - t0) * 1000)
        _emit({{"ok": True, "value": _normalize(result), "elapsedMs": elapsed_ms}})
    except Exception as exc:
        tb = traceback.format_exc()
        _emit({{"ok": False, "error": f"{{type(exc).__name__}}: {{exc}}\n{{tb}}".strip()}})

if __name__ == "__main__":
    _main()
"#
    )
}

// ============================================================================
// Java Runner Harness Generator (Zero external dependencies)
// ============================================================================

fn generate_java_runner(question: &RawQuestion, method_name: &str, sentinel: &str) -> String {
    let mut arg_conversions = String::new();
    let mut call_args = Vec::new();
    for (i, inp) in question.inputs.iter().enumerate() {
        let conv = java_from_json_expr(&inp.data_type, &format!("args.get({i})"));
        let jtype = to_java_type(&inp.data_type);
        arg_conversions.push_str(&format!("            {jtype} arg{i} = {conv};\n"));
        call_args.push(format!("arg{i}"));
    }

    let invoke_line = format!(
        "Object result = sol.{method_name}({});",
        call_args.join(", ")
    );
    let sent_escaped = json!(sentinel).to_string();

    format!(
        r#"import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.*;

public class _VexelRunner {{
    private static final String SENTINEL = {sent_escaped};

    public static void main(String[] argsArr) {{
        String raw = readAllStdin();
        try {{
            Object parsed = parseJson(raw.trim().isEmpty() ? "[]" : raw);
            if (!(parsed instanceof List<?>)) {{
                emitError("Input payload must be a JSON array.");
                return;
            }}
            @SuppressWarnings("unchecked")
            List<Object> args = (List<Object>) parsed;

            {class_name} sol = new {class_name}();
{arg_conversions}
            long t0 = System.nanoTime();
            {invoke_line}
            long elapsedMs = (System.nanoTime() - t0) / 1_000_000L;

            System.out.println();
            System.out.println(SENTINEL + ":{{\"ok\":true,\"value\":" + toJson(result) + ",\"elapsedMs\":" + elapsedMs + "}}");
            System.out.flush();
        }} catch (Throwable t) {{
            StringWriter sw = new StringWriter();
            t.printStackTrace(new PrintWriter(sw));
            emitError(t.toString() + "\n" + sw.toString());
        }}
    }}

    private static void emitError(String msg) {{
        System.out.println();
        System.out.println(SENTINEL + ":{{\"ok\":false,\"error\":" + quote(msg) + "}}");
        System.out.flush();
    }}

    private static String readAllStdin() {{
        try {{
            ByteArrayOutputStream bos = new ByteArrayOutputStream();
            byte[] buf = new byte[4096];
            int n;
            while ((n = System.in.read(buf)) != -1) {{
                bos.write(buf, 0, n);
            }}
            return new String(bos.toByteArray(), StandardCharsets.UTF_8);
        }} catch (IOException e) {{
            return "[]";
        }}
    }}

    // ---------- Type Conversions ----------
    static int asInt(Object o) {{ return ((Number) o).intValue(); }}
    static long asLong(Object o) {{ return ((Number) o).longValue(); }}
    static float asFloat(Object o) {{ return ((Number) o).floatValue(); }}
    static double asDouble(Object o) {{ return ((Number) o).doubleValue(); }}
    static boolean asBool(Object o) {{ return (Boolean) o; }}
    static char asChar(Object o) {{ String s = String.valueOf(o); return s.isEmpty() ? '\0' : s.charAt(0); }}
    static String asString(Object o) {{ return o == null ? null : String.valueOf(o); }}

    @SuppressWarnings("unchecked")
    static List<Object> asList(Object o) {{ return o == null ? new ArrayList<>() : (List<Object>) o; }}

    static int[] asIntArray(Object o) {{
        List<Object> l = asList(o); int[] r = new int[l.size()];
        for (int i = 0; i < l.size(); i++) r[i] = asInt(l.get(i));
        return r;
    }}
    static long[] asLongArray(Object o) {{
        List<Object> l = asList(o); long[] r = new long[l.size()];
        for (int i = 0; i < l.size(); i++) r[i] = asLong(l.get(i));
        return r;
    }}
    static float[] asFloatArray(Object o) {{
        List<Object> l = asList(o); float[] r = new float[l.size()];
        for (int i = 0; i < l.size(); i++) r[i] = asFloat(l.get(i));
        return r;
    }}
    static double[] asDoubleArray(Object o) {{
        List<Object> l = asList(o); double[] r = new double[l.size()];
        for (int i = 0; i < l.size(); i++) r[i] = asDouble(l.get(i));
        return r;
    }}
    static boolean[] asBoolArray(Object o) {{
        List<Object> l = asList(o); boolean[] r = new boolean[l.size()];
        for (int i = 0; i < l.size(); i++) r[i] = asBool(l.get(i));
        return r;
    }}
    static char[] asCharArray(Object o) {{
        List<Object> l = asList(o); char[] r = new char[l.size()];
        for (int i = 0; i < l.size(); i++) r[i] = asChar(l.get(i));
        return r;
    }}
    static String[] asStringArray(Object o) {{
        List<Object> l = asList(o); String[] r = new String[l.size()];
        for (int i = 0; i < l.size(); i++) r[i] = asString(l.get(i));
        return r;
    }}
    static int[][] asIntMatrix(Object o) {{
        List<Object> l = asList(o); int[][] r = new int[l.size()][];
        for (int i = 0; i < l.size(); i++) r[i] = asIntArray(l.get(i));
        return r;
    }}
    static long[][] asLongMatrix(Object o) {{
        List<Object> l = asList(o); long[][] r = new long[l.size()][];
        for (int i = 0; i < l.size(); i++) r[i] = asLongArray(l.get(i));
        return r;
    }}
    static double[][] asDoubleMatrix(Object o) {{
        List<Object> l = asList(o); double[][] r = new double[l.size()][];
        for (int i = 0; i < l.size(); i++) r[i] = asDoubleArray(l.get(i));
        return r;
    }}
    static boolean[][] asBoolMatrix(Object o) {{
        List<Object> l = asList(o); boolean[][] r = new boolean[l.size()][];
        for (int i = 0; i < l.size(); i++) r[i] = asBoolArray(l.get(i));
        return r;
    }}
    static char[][] asCharMatrix(Object o) {{
        List<Object> l = asList(o); char[][] r = new char[l.size()][];
        for (int i = 0; i < l.size(); i++) r[i] = asCharArray(l.get(i));
        return r;
    }}
    static String[][] asStringMatrix(Object o) {{
        List<Object> l = asList(o); String[][] r = new String[l.size()][];
        for (int i = 0; i < l.size(); i++) r[i] = asStringArray(l.get(i));
        return r;
    }}
    static List<Integer> asIntList(Object o) {{
        List<Integer> r = new ArrayList<>(); for (Object x : asList(o)) r.add(asInt(x)); return r;
    }}
    static List<Long> asLongList(Object o) {{
        List<Long> r = new ArrayList<>(); for (Object x : asList(o)) r.add(asLong(x)); return r;
    }}
    static List<Double> asDoubleList(Object o) {{
        List<Double> r = new ArrayList<>(); for (Object x : asList(o)) r.add(asDouble(x)); return r;
    }}
    static List<Float> asFloatList(Object o) {{
        List<Float> r = new ArrayList<>(); for (Object x : asList(o)) r.add(asFloat(x)); return r;
    }}
    static List<Boolean> asBoolList(Object o) {{
        List<Boolean> r = new ArrayList<>(); for (Object x : asList(o)) r.add(asBool(x)); return r;
    }}
    static List<String> asStringList(Object o) {{
        List<String> r = new ArrayList<>(); for (Object x : asList(o)) r.add(asString(x)); return r;
    }}
    static List<Character> asCharList(Object o) {{
        List<Character> r = new ArrayList<>(); for (Object x : asList(o)) r.add(asChar(x)); return r;
    }}
    static List<List<Integer>> asIntMatrixList(Object o) {{
        List<List<Integer>> r = new ArrayList<>(); for (Object x : asList(o)) r.add(asIntList(x)); return r;
    }}
    static List<List<String>> asStringMatrixList(Object o) {{
        List<List<String>> r = new ArrayList<>(); for (Object x : asList(o)) r.add(asStringList(x)); return r;
    }}
    static List<List<Double>> asDoubleMatrixList(Object o) {{
        List<List<Double>> r = new ArrayList<>(); for (Object x : asList(o)) r.add(asDoubleList(x)); return r;
    }}
    @SuppressWarnings("unchecked")
    static Map<String, Object> asObjMap(Object o) {{ return o == null ? new LinkedHashMap<>() : (Map<String, Object>) o; }}
    static Map<String, Integer> asStrIntMap(Object o) {{
        Map<String, Integer> r = new LinkedHashMap<>();
        for (Map.Entry<String, Object> e : asObjMap(o).entrySet()) r.put(e.getKey(), asInt(e.getValue()));
        return r;
    }}
    static Map<String, String> asStrStrMap(Object o) {{
        Map<String, String> r = new LinkedHashMap<>();
        for (Map.Entry<String, Object> e : asObjMap(o).entrySet()) r.put(e.getKey(), asString(e.getValue()));
        return r;
    }}
    static Map<String, Double> asStrDoubleMap(Object o) {{
        Map<String, Double> r = new LinkedHashMap<>();
        for (Map.Entry<String, Object> e : asObjMap(o).entrySet()) r.put(e.getKey(), asDouble(e.getValue()));
        return r;
    }}
    static Map<String, Boolean> asStrBoolMap(Object o) {{
        Map<String, Boolean> r = new LinkedHashMap<>();
        for (Map.Entry<String, Object> e : asObjMap(o).entrySet()) r.put(e.getKey(), asBool(e.getValue()));
        return r;
    }}
    static Map<Integer, Integer> asIntIntMap(Object o) {{
        Map<Integer, Integer> r = new LinkedHashMap<>();
        for (Map.Entry<String, Object> e : asObjMap(o).entrySet()) r.put(Integer.parseInt(e.getKey()), asInt(e.getValue()));
        return r;
    }}
    static Map<Integer, String> asIntStrMap(Object o) {{
        Map<Integer, String> r = new LinkedHashMap<>();
        for (Map.Entry<String, Object> e : asObjMap(o).entrySet()) r.put(Integer.parseInt(e.getKey()), asString(e.getValue()));
        return r;
    }}

    // ---------- Minimal JSON Serializer ----------
    static String quote(String s) {{
        StringBuilder sb = new StringBuilder("\"");
        for (int i = 0; i < s.length(); i++) {{
            char c = s.charAt(i);
            switch (c) {{
                case '"': sb.append("\\\""); break;
                case '\\': sb.append("\\\\"); break;
                case '\b': sb.append("\\b"); break;
                case '\f': sb.append("\\f"); break;
                case '\n': sb.append("\\n"); break;
                case '\r': sb.append("\\r"); break;
                case '\t': sb.append("\\t"); break;
                default:
                    if (c < 0x20) sb.append(String.format("\\u%04x", (int) c));
                    else sb.append(c);
            }}
        }}
        sb.append('"');
        return sb.toString();
    }}

    static String toJson(Object val) {{
        if (val == null) return "null";
        if (val instanceof Boolean || val instanceof Number) return String.valueOf(val);
        if (val instanceof String || val instanceof Character) return quote(String.valueOf(val));
        if (val instanceof int[]) {{
            int[] a = (int[]) val; StringBuilder sb = new StringBuilder("[");
            for (int i = 0; i < a.length; i++) {{ if (i > 0) sb.append(','); sb.append(a[i]); }}
            return sb.append(']').toString();
        }}
        if (val instanceof long[]) {{
            long[] a = (long[]) val; StringBuilder sb = new StringBuilder("[");
            for (int i = 0; i < a.length; i++) {{ if (i > 0) sb.append(','); sb.append(a[i]); }}
            return sb.append(']').toString();
        }}
        if (val instanceof double[]) {{
            double[] a = (double[]) val; StringBuilder sb = new StringBuilder("[");
            for (int i = 0; i < a.length; i++) {{ if (i > 0) sb.append(','); sb.append(a[i]); }}
            return sb.append(']').toString();
        }}
        if (val instanceof float[]) {{
            float[] a = (float[]) val; StringBuilder sb = new StringBuilder("[");
            for (int i = 0; i < a.length; i++) {{ if (i > 0) sb.append(','); sb.append(a[i]); }}
            return sb.append(']').toString();
        }}
        if (val instanceof boolean[]) {{
            boolean[] a = (boolean[]) val; StringBuilder sb = new StringBuilder("[");
            for (int i = 0; i < a.length; i++) {{ if (i > 0) sb.append(','); sb.append(a[i]); }}
            return sb.append(']').toString();
        }}
        if (val instanceof char[]) {{
            char[] a = (char[]) val; StringBuilder sb = new StringBuilder("[");
            for (int i = 0; i < a.length; i++) {{ if (i > 0) sb.append(','); sb.append(quote(String.valueOf(a[i]))); }}
            return sb.append(']').toString();
        }}
        if (val instanceof Object[]) {{
            Object[] a = (Object[]) val; StringBuilder sb = new StringBuilder("[");
            for (int i = 0; i < a.length; i++) {{ if (i > 0) sb.append(','); sb.append(toJson(a[i])); }}
            return sb.append(']').toString();
        }}
        if (val instanceof Collection<?>) {{
            StringBuilder sb = new StringBuilder("["); boolean first = true;
            for (Object item : (Collection<?>) val) {{ if (!first) sb.append(','); first = false; sb.append(toJson(item)); }}
            return sb.append(']').toString();
        }}
        if (val instanceof Map<?, ?>) {{
            StringBuilder sb = new StringBuilder("{{"); boolean first = true;
            for (Map.Entry<?, ?> e : ((Map<?, ?>) val).entrySet()) {{
                if (!first) sb.append(','); first = false;
                sb.append(quote(String.valueOf(e.getKey()))).append(':').append(toJson(e.getValue()));
            }}
            return sb.append('}}').toString();
        }}
        return quote(String.valueOf(val));
    }}

    // ---------- Minimal JSON Parser ----------
    static Object parseJson(String s) {{ return new JsonParser(s).parse(); }}

    static class JsonParser {{
        final String s; int i = 0;
        JsonParser(String s) {{ this.s = s; }}
        void ws() {{ while (i < s.length() && Character.isWhitespace(s.charAt(i))) i++; }}
        Object parse() {{
            ws();
            if (i >= s.length()) return null;
            char c = s.charAt(i);
            if (c == '[') return parseArray();
            if (c == '{{') return parseObject();
            if (c == '"') return parseString();
            if (c == 't') {{ i += 4; return Boolean.TRUE; }}
            if (c == 'f') {{ i += 5; return Boolean.FALSE; }}
            if (c == 'n') {{ i += 4; return null; }}
            return parseNumber();
        }}
        List<Object> parseArray() {{
            List<Object> list = new ArrayList<>(); i++; ws();
            if (i < s.length() && s.charAt(i) == ']') {{ i++; return list; }}
            while (i < s.length()) {{
                list.add(parse()); ws();
                if (i < s.length() && s.charAt(i) == ',') {{ i++; continue; }}
                if (i < s.length() && s.charAt(i) == ']') {{ i++; break; }}
            }}
            return list;
        }}
        Map<String, Object> parseObject() {{
            Map<String, Object> map = new LinkedHashMap<>(); i++; ws();
            if (i < s.length() && s.charAt(i) == '}}') {{ i++; return map; }}
            while (i < s.length()) {{
                ws(); String key = parseString(); ws(); i++; // ':'
                Object val = parse(); map.put(key, val); ws();
                if (i < s.length() && s.charAt(i) == ',') {{ i++; continue; }}
                if (i < s.length() && s.charAt(i) == '}}') {{ i++; break; }}
            }}
            return map;
        }}
        String parseString() {{
            StringBuilder sb = new StringBuilder(); i++;
            while (i < s.length()) {{
                char c = s.charAt(i++);
                if (c == '"') break;
                if (c == '\\' && i < s.length()) {{
                    char e = s.charAt(i++);
                    switch (e) {{
                        case '"': sb.append('"'); break;
                        case '\\': sb.append('\\'); break;
                        case '/': sb.append('/'); break;
                        case 'b': sb.append('\b'); break;
                        case 'f': sb.append('\f'); break;
                        case 'n': sb.append('\n'); break;
                        case 'r': sb.append('\r'); break;
                        case 't': sb.append('\t'); break;
                        case 'u':
                            String hex = s.substring(i, i + 4); i += 4;
                            sb.append((char) Integer.parseInt(hex, 16)); break;
                        default: sb.append(e);
                    }}
                }} else sb.append(c);
            }}
            return sb.toString();
        }}
        Number parseNumber() {{
            int start = i; boolean isFloat = false;
            if (s.charAt(i) == '-') i++;
            while (i < s.length()) {{
                char c = s.charAt(i);
                if (c == '.' || c == 'e' || c == 'E') isFloat = true;
                if (Character.isDigit(c) || c == '.' || c == 'e' || c == 'E' || c == '+' || c == '-') i++;
                else break;
            }}
            String num = s.substring(start, i);
            if (isFloat) return Double.parseDouble(num);
            long lv = Long.parseLong(num);
            if (lv >= Integer.MIN_VALUE && lv <= Integer.MAX_VALUE) return (int) lv;
            return lv;
        }}
    }}
}}
"#,
        class_name = question.class_name,
        arg_conversions = arg_conversions,
        invoke_line = invoke_line,
        sent_escaped = sent_escaped,
    )
}

fn to_java_type(raw: &str) -> String {
    match normalize_type(raw).as_str() {
        "int" | "integer" => "int".into(),
        "Integer" => "Integer".into(),
        "long" => "long".into(),
        "Long" => "Long".into(),
        "float" => "float".into(),
        "Float" => "Float".into(),
        "double" => "double".into(),
        "Double" => "Double".into(),
        "boolean" | "bool" => "boolean".into(),
        "Boolean" => "Boolean".into(),
        "char" => "char".into(),
        "Character" => "Character".into(),
        "String" | "string" | "str" => "String".into(),
        "int[]" => "int[]".into(),
        "long[]" => "long[]".into(),
        "float[]" => "float[]".into(),
        "double[]" => "double[]".into(),
        "boolean[]" | "bool[]" => "boolean[]".into(),
        "char[]" => "char[]".into(),
        "String[]" | "string[]" | "str[]" => "String[]".into(),
        "int[][]" => "int[][]".into(),
        "long[][]" => "long[][]".into(),
        "double[][]" => "double[][]".into(),
        "boolean[][]" => "boolean[][]".into(),
        "char[][]" => "char[][]".into(),
        "String[][]" | "string[][]" => "String[][]".into(),
        "List<Integer>" | "list[int]" => "List<Integer>".into(),
        "List<Long>" => "List<Long>".into(),
        "List<Double>" | "list[float]" => "List<Double>".into(),
        "List<Float>" => "List<Float>".into(),
        "List<Boolean>" | "list[bool]" => "List<Boolean>".into(),
        "List<String>" | "list[str]" => "List<String>".into(),
        "List<Character>" => "List<Character>".into(),
        "List<List<Integer>>" | "list[list[int]]" => "List<List<Integer>>".into(),
        "List<List<String>>" | "list[list[str]]" => "List<List<String>>".into(),
        "List<List<Double>>" => "List<List<Double>>".into(),
        "Map<String,Integer>" => "Map<String, Integer>".into(),
        "Map<String,String>" => "Map<String, String>".into(),
        "Map<String,Double>" => "Map<String, Double>".into(),
        "Map<String,Boolean>" => "Map<String, Boolean>".into(),
        "Map<Integer,Integer>" => "Map<Integer, Integer>".into(),
        "Map<Integer,String>" => "Map<Integer, String>".into(),
        _ => "Object".into(),
    }
}

fn java_from_json_expr(raw: &str, expr: &str) -> String {
    match normalize_type(raw).as_str() {
        "int" | "integer" | "Integer" => format!("asInt({expr})"),
        "long" | "Long" => format!("asLong({expr})"),
        "float" | "Float" => format!("asFloat({expr})"),
        "double" | "Double" => format!("asDouble({expr})"),
        "boolean" | "bool" | "Boolean" => format!("asBool({expr})"),
        "char" | "Character" => format!("asChar({expr})"),
        "String" | "string" | "str" => format!("asString({expr})"),
        "int[]" => format!("asIntArray({expr})"),
        "long[]" => format!("asLongArray({expr})"),
        "float[]" => format!("asFloatArray({expr})"),
        "double[]" => format!("asDoubleArray({expr})"),
        "boolean[]" | "bool[]" => format!("asBoolArray({expr})"),
        "char[]" => format!("asCharArray({expr})"),
        "String[]" | "string[]" | "str[]" => format!("asStringArray({expr})"),
        "int[][]" => format!("asIntMatrix({expr})"),
        "long[][]" => format!("asLongMatrix({expr})"),
        "double[][]" => format!("asDoubleMatrix({expr})"),
        "boolean[][]" => format!("asBoolMatrix({expr})"),
        "char[][]" => format!("asCharMatrix({expr})"),
        "String[][]" | "string[][]" => format!("asStringMatrix({expr})"),
        "List<Integer>" | "list[int]" => format!("asIntList({expr})"),
        "List<Long>" => format!("asLongList({expr})"),
        "List<Double>" | "list[float]" => format!("asDoubleList({expr})"),
        "List<Float>" => format!("asFloatList({expr})"),
        "List<Boolean>" | "list[bool]" => format!("asBoolList({expr})"),
        "List<String>" | "list[str]" => format!("asStringList({expr})"),
        "List<Character>" => format!("asCharList({expr})"),
        "List<List<Integer>>" | "list[list[int]]" => format!("asIntMatrixList({expr})"),
        "List<List<String>>" | "list[list[str]]" => format!("asStringMatrixList({expr})"),
        "List<List<Double>>" => format!("asDoubleMatrixList({expr})"),
        "Map<String,Integer>" => format!("asStrIntMap({expr})"),
        "Map<String,String>" => format!("asStrStrMap({expr})"),
        "Map<String,Double>" => format!("asStrDoubleMap({expr})"),
        "Map<String,Boolean>" => format!("asStrBoolMap({expr})"),
        "Map<Integer,Integer>" => format!("asIntIntMap({expr})"),
        "Map<Integer,String>" => format!("asIntStrMap({expr})"),
        _ => expr.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{InputParam, PublicExample};

    #[test]
    fn type_aware_comparison_works() {
        assert!(values_equal(&json!(3), &json!(3)));
        assert!(values_equal(&json!(3.0), &json!(3.0000001)));
        assert!(!values_equal(&json!(true), &json!(1)));
        assert!(!values_equal(&json!("3"), &json!(3)));
        assert!(values_equal(&json!([1, [2, "a"]]), &json!([1, [2, "a"]])));
        assert!(values_equal(
            &json!({"a": 1, "b": 2}),
            &json!({"b": 2, "a": 1})
        ));
        assert!(values_equal(&json!(null), &json!(null)));
    }

    #[test]
    fn executes_real_python_examples() {
        let q = RawQuestion {
            question: "Add Two".into(),
            difficulty: crate::models::Difficulty::Easy,
            description: "Sum two ints".into(),
            class_name: "Solution".into(),
            return_type: "int".into(),
            inputs: vec![
                InputParam { data_type: "int".into(), name: "a".into() },
                InputParam { data_type: "int".into(), name: "b".into() },
            ],
            examples: vec![
                PublicExample { input: vec![json!(2), json!(3)], output: json!(5), explanation: "".into() },
                PublicExample { input: vec![json!(-1), json!(4)], output: json!(3), explanation: "".into() },
            ],
            testcases: vec![],
            bonus_points: 0.0,
            negatives: 0.0,
        };
        let code = "class Solution:\n    def solve(self, a: int, b: int) -> int:\n        print('debug', a, b)\n        return a + b\n";
        let res = run_examples("python", code, &q, &AppSettings::default()).unwrap();
        assert!(res.compiled, "compile error: {:?}", res.compile_error);
        assert!(res.all_passed, "results: {:?}", res.results);
        assert_eq!(res.results[0].stdout, "debug 2 3");
    }

    #[test]
    fn executes_real_java_examples_when_jdk_available() {
        let settings = AppSettings::default();
        if !detect_all(&settings).java_ready {
            return;
        }
        let q = RawQuestion {
            question: "Add Two".into(),
            difficulty: crate::models::Difficulty::Easy,
            description: "Sum two ints".into(),
            class_name: "Solution".into(),
            return_type: "int".into(),
            inputs: vec![
                InputParam { data_type: "int".into(), name: "a".into() },
                InputParam { data_type: "int".into(), name: "b".into() },
            ],
            examples: vec![
                PublicExample { input: vec![json!(10), json!(20)], output: json!(30), explanation: "".into() },
            ],
            testcases: vec![],
            bonus_points: 0.0,
            negatives: 0.0,
        };
        let code = "class Solution {\n    public int solve(int a, int b) {\n        return a + b;\n    }\n}\n";
        let res = run_examples("java", code, &q, &settings).unwrap();
        assert!(res.compiled, "compile error: {:?}", res.compile_error);
        assert!(res.all_passed, "results: {:?}", res.results);
    }
}
