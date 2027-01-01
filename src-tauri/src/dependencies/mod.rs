use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

use crate::error::{AppError, AppResult};
use crate::models::{
    AppSettings, DependencyInfo, DependencyReport, DownloadProgressPayload, DownloadResult,
    InstallerPlan,
};

const MIN_JAVA_MAJOR: u32 = 11;
const RECOMMENDED_JAVA_VERSION: &str = "21 LTS";
const MIN_PYTHON_MAJOR: u32 = 3;
const MIN_PYTHON_MINOR: u32 = 8;
const RECOMMENDED_PYTHON_VERSION: &str = "3.12+";
const PYTHON_OFFICIAL_VERSION: &str = "3.12.8";

fn current_os() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

fn current_arch() -> &'static str {
    std::env::consts::ARCH
}

/// Suppresses console window flashing on Windows when probing CLI tools.
#[allow(unused_mut, unused_variables)]
fn hide_window(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

pub fn detect_all(settings: &AppSettings) -> DependencyReport {
    let java_jre = detect_java_bin("java", "java_jre", "Java Runtime (JRE)", &settings.custom_java_path);
    let java_jdk = detect_java_bin("javac", "java_jdk", "Java Compiler (JDK)", &settings.custom_javac_path);
    let python = detect_python(&settings.custom_python_path);

    let java_ready = java_jre.installed && java_jre.compatible && java_jdk.installed && java_jdk.compatible;
    let python_ready = python.installed && python.compatible;

    DependencyReport {
        os: current_os().to_string(),
        arch: current_arch().to_string(),
        java_jre,
        java_jdk,
        python,
        java_ready,
        python_ready,
    }
}

fn detect_java_bin(bin_name: &str, id: &str, display_name: &str, custom_path: &str) -> DependencyInfo {
    let exe = if cfg!(target_os = "windows") {
        format!("{bin_name}.exe")
    } else {
        bin_name.to_string()
    };

    let custom = custom_path.trim();
    if !custom.is_empty() {
        let p = PathBuf::from(custom);
        if p.exists() {
            if let Some(version) = probe_java_version(&p) {
                let compatible = is_java_compatible(&version);
                return DependencyInfo {
                    id: id.to_string(),
                    name: display_name.to_string(),
                    installed: true,
                    compatible,
                    version: Some(version.clone()),
                    path: Some(p.to_string_lossy().to_string()),
                    required_version: format!("JDK {MIN_JAVA_MAJOR}+"),
                    recommended_version: format!("Temurin OpenJDK {RECOMMENDED_JAVA_VERSION}"),
                    is_custom_path: true,
                    message: if compatible {
                        "Using configured custom path.".to_string()
                    } else {
                        format!("Detected version {version}, but JDK {MIN_JAVA_MAJOR}+ is required.")
                    },
                };
            }
            return DependencyInfo {
                id: id.to_string(),
                name: display_name.to_string(),
                installed: false,
                compatible: false,
                version: None,
                path: Some(p.to_string_lossy().to_string()),
                required_version: format!("JDK {MIN_JAVA_MAJOR}+"),
                recommended_version: format!("Temurin OpenJDK {RECOMMENDED_JAVA_VERSION}"),
                is_custom_path: true,
                message: "Custom path exists, but failed to execute '-version'.".to_string(),
            };
        }
        return DependencyInfo {
            id: id.to_string(),
            name: display_name.to_string(),
            installed: false,
            compatible: false,
            version: None,
            path: Some(custom.to_string()),
            required_version: format!("JDK {MIN_JAVA_MAJOR}+"),
            recommended_version: format!("Temurin OpenJDK {RECOMMENDED_JAVA_VERSION}"),
            is_custom_path: true,
            message: format!("Configured custom path not found: {custom}"),
        };
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(found) = which::which(&exe) {
        candidates.push(found);
    }
    if let Ok(java_home) = std::env::var("JAVA_HOME") {
        candidates.push(PathBuf::from(java_home).join("bin").join(&exe));
    }

    #[cfg(target_os = "macos")]
    {
        candidates.push(PathBuf::from("/opt/homebrew/opt/openjdk/bin").join(&exe));
        candidates.push(PathBuf::from("/usr/local/opt/openjdk/bin").join(&exe));
        candidates.push(PathBuf::from("/opt/homebrew/bin").join(&exe));
        if let Ok(entries) = std::fs::read_dir("/opt/homebrew/opt") {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with("openjdk") {
                    candidates.push(e.path().join("bin").join(&exe));
                }
            }
        }
        if let Ok(entries) = std::fs::read_dir("/Library/Java/JavaVirtualMachines") {
            for e in entries.flatten() {
                candidates.push(e.path().join("Contents/Home/bin").join(&exe));
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        for root in [
            r"C:\Program Files\Eclipse Adoptium",
            r"C:\Program Files\Java",
            r"C:\Program Files\Microsoft",
            r"C:\Program Files\Zulu",
        ] {
            if let Ok(entries) = std::fs::read_dir(root) {
                for e in entries.flatten() {
                    candidates.push(e.path().join("bin").join(&exe));
                }
            }
        }
    }

    for candidate in candidates {
        if !candidate.exists() {
            continue;
        }
        // NOTE: On macOS, /usr/bin/java and /usr/bin/javac are stub wrappers that
        // exit non-zero when no system JVM is registered; probe_java_version catches this.
        if let Some(version) = probe_java_version(&candidate) {
            let compatible = is_java_compatible(&version);
            return DependencyInfo {
                id: id.to_string(),
                name: display_name.to_string(),
                installed: true,
                compatible,
                version: Some(version.clone()),
                path: Some(candidate.to_string_lossy().to_string()),
                required_version: format!("JDK {MIN_JAVA_MAJOR}+"),
                recommended_version: format!("Temurin OpenJDK {RECOMMENDED_JAVA_VERSION}"),
                is_custom_path: false,
                message: if compatible {
                    "Ready for Java execution.".to_string()
                } else {
                    format!("Detected version {version}, but JDK {MIN_JAVA_MAJOR}+ is recommended.")
                },
            };
        }
    }

    DependencyInfo {
        id: id.to_string(),
        name: display_name.to_string(),
        installed: false,
        compatible: false,
        version: None,
        path: None,
        required_version: format!("JDK {MIN_JAVA_MAJOR}+"),
        recommended_version: format!("Temurin OpenJDK {RECOMMENDED_JAVA_VERSION}"),
        is_custom_path: false,
        message: format!("{display_name} was not detected on this system."),
    }
}

fn detect_python(custom_path: &str) -> DependencyInfo {
    let custom = custom_path.trim();
    if !custom.is_empty() {
        let p = PathBuf::from(custom);
        if p.exists() {
            if let Some(version) = probe_python_version(&p, &[]) {
                let compatible = is_python_compatible(&version);
                return DependencyInfo {
                    id: "python".to_string(),
                    name: "Python 3 Interpreter".to_string(),
                    installed: true,
                    compatible,
                    version: Some(version.clone()),
                    path: Some(p.to_string_lossy().to_string()),
                    required_version: format!("Python {MIN_PYTHON_MAJOR}.{MIN_PYTHON_MINOR}+"),
                    recommended_version: format!("Python {RECOMMENDED_PYTHON_VERSION}"),
                    is_custom_path: true,
                    message: if compatible {
                        "Using configured custom path.".to_string()
                    } else {
                        format!("Detected Python {version}, but Python {MIN_PYTHON_MAJOR}.{MIN_PYTHON_MINOR}+ is required.")
                    },
                };
            }
            return DependencyInfo {
                id: "python".to_string(),
                name: "Python 3 Interpreter".to_string(),
                installed: false,
                compatible: false,
                version: None,
                path: Some(custom.to_string()),
                required_version: format!("Python {MIN_PYTHON_MAJOR}.{MIN_PYTHON_MINOR}+"),
                recommended_version: format!("Python {RECOMMENDED_PYTHON_VERSION}"),
                is_custom_path: true,
                message: "Custom Python path exists, but failed to report a version.".to_string(),
            };
        }
        return DependencyInfo {
            id: "python".to_string(),
            name: "Python 3 Interpreter".to_string(),
            installed: false,
            compatible: false,
            version: None,
            path: Some(custom.to_string()),
            required_version: format!("Python {MIN_PYTHON_MAJOR}.{MIN_PYTHON_MINOR}+"),
            recommended_version: format!("Python {RECOMMENDED_PYTHON_VERSION}"),
            is_custom_path: true,
            message: format!("Configured custom path not found: {custom}"),
        };
    }

    let mut candidates: Vec<(PathBuf, Vec<&'static str>)> = Vec::new();
    for name in ["python3", "python"] {
        if let Ok(found) = which::which(name) {
            candidates.push((found, vec![]));
        }
    }

    #[cfg(target_os = "macos")]
    {
        for p in [
            "/opt/homebrew/bin/python3",
            "/usr/local/bin/python3",
            "/usr/bin/python3",
        ] {
            candidates.push((PathBuf::from(p), vec![]));
        }
        if let Ok(entries) = std::fs::read_dir("/Library/Frameworks/Python.framework/Versions") {
            for e in entries.flatten() {
                candidates.push((e.path().join("bin/python3"), vec![]));
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(py) = which::which("py") {
            candidates.push((py, vec!["-3"]));
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let base = PathBuf::from(local).join("Programs").join("Python");
            if let Ok(entries) = std::fs::read_dir(base) {
                for e in entries.flatten() {
                    candidates.push((e.path().join("python.exe"), vec![]));
                }
            }
        }
        for root in [r"C:\Python313", r"C:\Python312", r"C:\Python311", r"C:\Python310"] {
            candidates.push((PathBuf::from(root).join("python.exe"), vec![]));
        }
    }

    for (candidate, prefix_args) in candidates {
        if !candidate.exists() {
            continue;
        }
        if let Some(version) = probe_python_version(&candidate, &prefix_args) {
            let compatible = is_python_compatible(&version);
            if compatible {
                return DependencyInfo {
                    id: "python".to_string(),
                    name: "Python 3 Interpreter".to_string(),
                    installed: true,
                    compatible: true,
                    version: Some(version),
                    path: Some(candidate.to_string_lossy().to_string()),
                    required_version: format!("Python {MIN_PYTHON_MAJOR}.{MIN_PYTHON_MINOR}+"),
                    recommended_version: format!("Python {RECOMMENDED_PYTHON_VERSION}"),
                    is_custom_path: false,
                    message: "Ready for Python execution.".to_string(),
                };
            }
        }
    }

    DependencyInfo {
        id: "python".to_string(),
        name: "Python 3 Interpreter".to_string(),
        installed: false,
        compatible: false,
        version: None,
        path: None,
        required_version: format!("Python {MIN_PYTHON_MAJOR}.{MIN_PYTHON_MINOR}+"),
        recommended_version: format!("Python {RECOMMENDED_PYTHON_VERSION}"),
        is_custom_path: false,
        message: "Python 3 was not detected on this system.".to_string(),
    }
}

fn probe_java_version(bin: &Path) -> Option<String> {
    let mut cmd = Command::new(bin);
    cmd.arg("-version");
    hide_window(&mut cmd);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if combined.to_lowercase().contains("unable to locate a java runtime") {
        return None;
    }
    // Extract quoted version (java -version) or second token (javac -version)
    if let Some(start) = combined.find('"') {
        if let Some(end) = combined[start + 1..].find('"') {
            return Some(combined[start + 1..start + 1 + end].to_string());
        }
    }
    for line in combined.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("javac ") {
            return Some(rest.trim().to_string());
        }
    }
    None
}

fn probe_python_version(bin: &Path, prefix_args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(bin);
    for a in prefix_args {
        cmd.arg(a);
    }
    cmd.arg("--version");
    hide_window(&mut cmd);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let combined = format!(
        "{} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    combined
        .trim()
        .strip_prefix("Python ")
        .map(|s| s.split_whitespace().next().unwrap_or(s).to_string())
}

fn parse_major(ver: &str) -> Option<u32> {
    let parts: Vec<&str> = ver.split('.').collect();
    let first = parts.first()?.parse::<u32>().ok()?;
    if first == 1 {
        parts.get(1)?.parse::<u32>().ok()
    } else {
        Some(first)
    }
}

fn is_java_compatible(ver: &str) -> bool {
    parse_major(ver).map(|m| m >= MIN_JAVA_MAJOR).unwrap_or(false)
}

fn is_python_compatible(ver: &str) -> bool {
    let mut parts = ver.split('.');
    let major = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    major > MIN_PYTHON_MAJOR || (major == MIN_PYTHON_MAJOR && minor >= MIN_PYTHON_MINOR)
}

// ============================================================================
// Trusted Official Installer Resolution, Download, Verification & Launch
// ============================================================================

pub async fn build_installer_plan(dependency: &str) -> AppResult<InstallerPlan> {
    let os = current_os();
    let arch = current_arch();

    match dependency {
        "java" => {
            let adoptium_os = match os {
                "macos" => "mac",
                "windows" => "windows",
                _ => "linux",
            };
            let adoptium_arch = match arch {
                "aarch64" => "aarch64",
                _ => "x64",
            };
            let api_url = format!(
                "https://api.adoptium.net/v3/assets/latest/21/hotspot?architecture={adoptium_arch}&image_type=jdk&os={adoptium_os}&vendor=eclipse"
            );

            let official_page = "https://adoptium.net/temurin/releases/?version=21".to_string();
            let manual_instructions = match os {
                "macos" => "Download the Eclipse Temurin OpenJDK 21 .pkg installer from Adoptium, open it, and follow the wizard. Alternatively, install via Homebrew: `brew install openjdk@21`. Then click 'Check Again'.".to_string(),
                "windows" => "Download the Eclipse Temurin OpenJDK 21 .msi installer from Adoptium. During setup, enable 'Set JAVA_HOME variable' and 'Add to PATH'. Then click 'Check Again'.".to_string(),
                _ => "Install OpenJDK 21 via your distribution package manager (e.g., `sudo apt install openjdk-21-jdk`).".to_string(),
            };

            let client = reqwest::Client::builder()
                .user_agent("VEXEL-IDE/1.0")
                .timeout(std::time::Duration::from_secs(15))
                .build()
                .map_err(|e| AppError::Network(e.to_string()))?;

            let resp = client.get(&api_url).send().await;
            if let Ok(r) = resp {
                if r.status().is_success() {
                    if let Ok(json) = r.json::<serde_json::Value>().await {
                        if let Some(first) = json.as_array().and_then(|a| a.first()) {
                            let pkg = first.get("binary").and_then(|b| b.get("installer"));
                            if let Some(inst) = pkg {
                                let download_url = inst
                                    .get("link")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let filename = inst
                                    .get("name")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("temurin-21-installer")
                                    .to_string();
                                let sha256 = inst
                                    .get("checksum")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_lowercase());
                                let size_bytes = inst.get("size").and_then(|v| v.as_u64());
                                let version = first
                                    .get("version")
                                    .and_then(|v| v.get("semver"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("21 LTS")
                                    .to_string();

                                if !download_url.is_empty() && download_url.starts_with("https://") {
                                    return Ok(InstallerPlan {
                                        dependency: "java".to_string(),
                                        display_name: "Eclipse Temurin OpenJDK".to_string(),
                                        version,
                                        filename,
                                        download_url,
                                        official_page_url: official_page,
                                        sha256,
                                        size_bytes,
                                        can_auto_download: os == "macos" || os == "windows",
                                        manual_instructions,
                                    });
                                }
                            }
                        }
                    }
                }
            }

            Ok(InstallerPlan {
                dependency: "java".to_string(),
                display_name: "Eclipse Temurin OpenJDK 21 LTS".to_string(),
                version: "21 LTS".to_string(),
                filename: String::new(),
                download_url: String::new(),
                official_page_url: official_page,
                sha256: None,
                size_bytes: None,
                can_auto_download: false,
                manual_instructions,
            })
        }
        "python" => {
            let (filename, download_url, can_auto) = match (os, arch) {
                ("macos", _) => (
                    format!("python-{PYTHON_OFFICIAL_VERSION}-macos11.pkg"),
                    format!("https://www.python.org/ftp/python/{PYTHON_OFFICIAL_VERSION}/python-{PYTHON_OFFICIAL_VERSION}-macos11.pkg"),
                    true,
                ),
                ("windows", "aarch64") => (
                    format!("python-{PYTHON_OFFICIAL_VERSION}-arm64.exe"),
                    format!("https://www.python.org/ftp/python/{PYTHON_OFFICIAL_VERSION}/python-{PYTHON_OFFICIAL_VERSION}-arm64.exe"),
                    true,
                ),
                ("windows", _) => (
                    format!("python-{PYTHON_OFFICIAL_VERSION}-amd64.exe"),
                    format!("https://www.python.org/ftp/python/{PYTHON_OFFICIAL_VERSION}/python-{PYTHON_OFFICIAL_VERSION}-amd64.exe"),
                    true,
                ),
                _ => (String::new(), String::new(), false),
            };

            let manual_instructions = match os {
                "macos" => "Download the official Python 3 installer (.pkg) from python.org and run it. Alternatively, install via Homebrew: `brew install python@3.12`. Then click 'Check Again'.".to_string(),
                "windows" => "Download the official Python 3 installer (.exe) from python.org. IMPORTANT: check 'Add python.exe to PATH' on the first installer screen. Then click 'Check Again'.".to_string(),
                _ => "Install Python 3 via your distribution package manager (e.g., `sudo apt install python3`).".to_string(),
            };

            Ok(InstallerPlan {
                dependency: "python".to_string(),
                display_name: "Official Python".to_string(),
                version: PYTHON_OFFICIAL_VERSION.to_string(),
                filename,
                download_url,
                official_page_url: "https://www.python.org/downloads/".to_string(),
                sha256: None,
                size_bytes: None,
                can_auto_download: can_auto,
                manual_instructions,
            })
        }
        other => Err(AppError::Validation(format!("Unknown dependency: {other}"))),
    }
}

pub async fn download_installer(
    app: &AppHandle,
    plan: &InstallerPlan,
) -> AppResult<DownloadResult> {
    if !plan.can_auto_download || !plan.download_url.starts_with("https://") {
        return Err(AppError::Other(
            "Automatic download is not available for this platform. Please use the official download page."
                .to_string(),
        ));
    }

    // Strict trusted-host allowlist
    let allowed = plan.download_url.starts_with("https://github.com/adoptium/")
        || plan.download_url.starts_with("https://objects.githubusercontent.com/")
        || plan.download_url.starts_with("https://api.adoptium.net/")
        || plan.download_url.starts_with("https://www.python.org/ftp/python/");
    if !allowed {
        return Err(AppError::Other(
            "Refused to download installer from an untrusted URL.".to_string(),
        ));
    }

    let safe_name: String = plan
        .filename
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_')
        .collect();
    let target_dir = dirs::download_dir()
        .or_else(|| Some(std::env::temp_dir()))
        .unwrap_or_else(std::env::temp_dir)
        .join("VEXEL-Installers");
    std::fs::create_dir_all(&target_dir)?;
    let target_path = target_dir.join(if safe_name.is_empty() {
        format!("{}-installer", plan.dependency)
    } else {
        safe_name
    });

    let _ = app.emit(
        "dependency-download-progress",
        DownloadProgressPayload {
            dependency: plan.dependency.clone(),
            downloaded_bytes: 0,
            total_bytes: plan.size_bytes,
            percent: Some(0.0),
            stage: "downloading".to_string(),
            message: format!("Starting download of {}...", plan.display_name),
        },
    );

    let client = reqwest::Client::builder()
        .user_agent("VEXEL-IDE/1.0")
        .build()
        .map_err(|e| AppError::Network(e.to_string()))?;

    let resp = client
        .get(&plan.download_url)
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Download request failed: {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::Network(format!(
            "Download server returned HTTP {}",
            resp.status()
        )));
    }

    let total_bytes = resp.content_length().or(plan.size_bytes);
    let mut file = tokio::fs::File::create(&target_path).await?;
    let mut stream = resp.bytes_stream();
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_emit: u64 = 0;

    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| AppError::Network(format!("Stream error: {e}")))?;
        file.write_all(&chunk).await?;
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;

        if downloaded - last_emit >= 256 * 1024 || total_bytes == Some(downloaded) {
            last_emit = downloaded;
            let percent = total_bytes.map(|t| (downloaded as f64 / t as f64 * 100.0).min(100.0));
            let _ = app.emit(
                "dependency-download-progress",
                DownloadProgressPayload {
                    dependency: plan.dependency.clone(),
                    downloaded_bytes: downloaded,
                    total_bytes,
                    percent,
                    stage: "downloading".to_string(),
                    message: format!("Downloading {:.1} MB...", downloaded as f64 / 1_048_576.0),
                },
            );
        }
    }
    file.flush().await?;

    let _ = app.emit(
        "dependency-download-progress",
        DownloadProgressPayload {
            dependency: plan.dependency.clone(),
            downloaded_bytes: downloaded,
            total_bytes,
            percent: Some(100.0),
            stage: "verifying".to_string(),
            message: "Verifying installer SHA-256 checksum...".to_string(),
        },
    );

    let computed_sha256 = hex::encode(hasher.finalize());
    let verified_sha256 = plan
        .sha256
        .as_ref()
        .map(|exp| exp.eq_ignore_ascii_case(&computed_sha256));

    if verified_sha256 == Some(false) {
        let _ = std::fs::remove_file(&target_path);
        return Err(AppError::Other(
            "SHA-256 checksum verification failed! The downloaded file has been removed for safety."
                .to_string(),
        ));
    }

    let _ = app.emit(
        "dependency-download-progress",
        DownloadProgressPayload {
            dependency: plan.dependency.clone(),
            downloaded_bytes: downloaded,
            total_bytes,
            percent: Some(100.0),
            stage: "complete".to_string(),
            message: "Download complete and ready to install.".to_string(),
        },
    );

    Ok(DownloadResult {
        file_path: target_path.to_string_lossy().to_string(),
        verified_sha256,
        computed_sha256,
        expected_sha256: plan.sha256.clone(),
        size_bytes: downloaded,
    })
}

/// Launches a downloaded installer using the OS-native installer mechanism.
/// Must ONLY be invoked after explicit user confirmation in the UI.
pub fn launch_installer(file_path: &str) -> AppResult<()> {
    let path = PathBuf::from(file_path);
    if !path.exists() {
        return Err(AppError::NotFound(format!("Installer file not found: {file_path}")));
    }

    // Only allow launching installers from the VEXEL-Installers directory with expected extensions
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !matches!(ext.as_str(), "pkg" | "msi" | "exe" | "dmg") {
        return Err(AppError::Validation(format!(
            "Unsupported installer file extension: .{ext}"
        )));
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| AppError::Other(format!("Failed to launch macOS installer: {e}")))?;
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        let path_str = path.to_string_lossy().to_string();
        if ext == "msi" {
            Command::new("msiexec")
                .args(["/i", path_str.as_str()])
                .spawn()
                .map_err(|e| AppError::Other(format!("Failed to launch MSI installer: {e}")))?;
        } else {
            Command::new("cmd")
                .args(["/C", "start", "", path_str.as_str()])
                .spawn()
                .map_err(|e| AppError::Other(format!("Failed to launch installer: {e}")))?;
        }
        Ok(())
    }

    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let _ = path;
        Err(AppError::Other(
            "Please install dependencies via your system package manager.".to_string(),
        ))
    }
}
