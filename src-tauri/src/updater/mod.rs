use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::process::Command;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

use crate::error::{AppError, AppResult};

const GITHUB_OWNER: &str = "Ritwik-Sh";
const GITHUB_REPO: &str = "Vexel";
const RELEASES_PAGE_URL: &str = "https://github.com/Ritwik-Sh/Vexel/releases";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub has_release: bool,
    pub release_name: Option<String>,
    pub release_notes: Option<String>,
    pub release_url: String,
    pub published_at: Option<String>,
    pub asset_name: Option<String>,
    pub asset_download_url: Option<String>,
    pub asset_size_bytes: Option<u64>,
    pub asset_sha256: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDownloadResult {
    pub file_path: String,
    pub verified_sha256: Option<bool>,
    pub computed_sha256: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressPayload {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<f64>,
    pub stage: String,
    pub message: string_compat::StringOrOwned,
}

mod string_compat {
    pub type StringOrOwned = String;
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let cleaned = raw.trim().trim_start_matches(['v', 'V']);
    let core = cleaned.split('-').next()?.split('+').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

fn pick_platform_asset(assets: &[serde_json::Value]) -> Option<(String, String, Option<u64>, Option<String>)> {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;

    let mut best: Option<(i32, String, String, Option<u64>, Option<String>)> = None;

    for asset in assets {
        let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let url = asset
            .get("browser_download_url")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if name.is_empty() || !url.starts_with("https://") {
            continue;
        }
        let lower = name.to_lowercase();
        let size = asset.get("size").and_then(|v| v.as_u64());
        let sha256 = asset
            .get("digest")
            .and_then(|v| v.as_str())
            .and_then(|d| d.strip_prefix("sha256:"))
            .map(|h| h.to_lowercase());

        let score = match os {
            "macos" => {
                if lower.ends_with(".dmg") {
                    if arch == "aarch64" && (lower.contains("aarch64") || lower.contains("arm64")) {
                        100
                    } else if arch == "x86_64" && (lower.contains("x64") || lower.contains("x86_64")) {
                        100
                    } else {
                        50
                    }
                } else {
                    0
                }
            }
            "windows" => {
                if lower.ends_with(".exe") && lower.contains("setup") {
                    100
                } else if lower.ends_with(".msi") {
                    90
                } else if lower.ends_with(".exe") {
                    70
                } else {
                    0
                }
            }
            _ => 0,
        };

        if score > 0 && best.as_ref().map(|b| score > b.0).unwrap_or(true) {
            best = Some((score, name.to_string(), url.to_string(), size, sha256));
        }
    }

    best.map(|(_, n, u, s, d)| (n, u, s, d))
}

pub async fn check_for_updates() -> AppResult<UpdateCheckResult> {
    let current_version = include_str!("../../../VERSION").trim().to_string();
    let api_url = format!(
        "https://api.github.com/repos/{GITHUB_OWNER}/{GITHUB_REPO}/releases/latest"
    );

    let client = reqwest::Client::builder()
        .user_agent("VEXEL-IDE/1.0")
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| AppError::Network(e.to_string()))?;

    let resp = client
        .get(&api_url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Could not reach GitHub: {e}")))?;

    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(UpdateCheckResult {
            current_version,
            latest_version: None,
            update_available: false,
            has_release: false,
            release_name: None,
            release_notes: None,
            release_url: RELEASES_PAGE_URL.to_string(),
            published_at: None,
            asset_name: None,
            asset_download_url: None,
            asset_size_bytes: None,
            asset_sha256: None,
            message: "No published GitHub Releases found yet. Publish a release tag (e.g. v1.0.1) to enable updates.".to_string(),
        });
    }

    if !resp.status().is_success() {
        return Err(AppError::Network(format!(
            "GitHub API returned HTTP {}.",
            resp.status()
        )));
    }

    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| AppError::Network(format!("Invalid GitHub response: {e}")))?;

    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let latest_version = if tag.is_empty() {
        None
    } else {
        Some(tag.trim_start_matches(['v', 'V']).to_string())
    };
    let release_name = json
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let release_notes = json
        .get("body")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string());
    let release_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or(RELEASES_PAGE_URL)
        .to_string();
    let published_at = json
        .get("published_at")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let update_available = latest_version
        .as_deref()
        .map(|lv| is_newer(lv, &current_version))
        .unwrap_or(false);

    let (asset_name, asset_download_url, asset_size_bytes, asset_sha256) = json
        .get("assets")
        .and_then(|v| v.as_array())
        .and_then(|arr| pick_platform_asset(arr))
        .map(|(n, u, s, d)| (Some(n), Some(u), s, d))
        .unwrap_or((None, None, None, None));

    let message = if update_available {
        format!(
            "Version {} is available (you have {}).",
            latest_version.as_deref().unwrap_or("latest"),
            current_version
        )
    } else {
        format!("You are running the latest version ({current_version}).")
    };

    Ok(UpdateCheckResult {
        current_version,
        latest_version,
        update_available,
        has_release: true,
        release_name,
        release_notes,
        release_url,
        published_at,
        asset_name,
        asset_download_url,
        asset_size_bytes,
        asset_sha256,
        message,
    })
}

pub async fn download_update(
    app: &AppHandle,
    download_url: &str,
    filename: &str,
    expected_sha256: Option<&str>,
    size_bytes: Option<u64>,
) -> AppResult<UpdateDownloadResult> {
    let allowed = download_url.starts_with("https://github.com/Ritwik-Sh/Vexel/")
        || download_url.starts_with("https://objects.githubusercontent.com/");
    if !allowed {
        return Err(AppError::Other(
            "Refused to download update from an untrusted URL.".to_string(),
        ));
    }

    let safe_name: String = filename
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_')
        .collect();
    let target_dir = dirs::download_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("VEXEL-Updates");
    std::fs::create_dir_all(&target_dir)?;
    let target_path = target_dir.join(if safe_name.is_empty() {
        "vexel-update-installer".to_string()
    } else {
        safe_name
    });

    let _ = app.emit(
        "update-download-progress",
        UpdateProgressPayload {
            downloaded_bytes: 0,
            total_bytes: size_bytes,
            percent: Some(0.0),
            stage: "downloading".to_string(),
            message: "Connecting to GitHub Releases…".to_string(),
        },
    );

    let client = reqwest::Client::builder()
        .user_agent("VEXEL-IDE/1.0")
        .build()
        .map_err(|e| AppError::Network(e.to_string()))?;

    let resp = client
        .get(download_url)
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Update download failed: {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::Network(format!(
            "Download server returned HTTP {}.",
            resp.status()
        )));
    }

    let total_bytes = resp.content_length().or(size_bytes);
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

        if downloaded - last_emit >= 128 * 1024 || total_bytes == Some(downloaded) {
            last_emit = downloaded;
            let percent = total_bytes.map(|t| (downloaded as f64 / t as f64 * 100.0).min(100.0));
            let _ = app.emit(
                "update-download-progress",
                UpdateProgressPayload {
                    downloaded_bytes: downloaded,
                    total_bytes,
                    percent,
                    stage: "downloading".to_string(),
                    message: format!("Downloading {:.1} MB…", downloaded as f64 / 1_048_576.0),
                },
            );
        }
    }
    file.flush().await?;

    let computed_sha256 = hex::encode(hasher.finalize());
    let verified_sha256 = expected_sha256.map(|exp| exp.eq_ignore_ascii_case(&computed_sha256));
    if verified_sha256 == Some(false) {
        let _ = std::fs::remove_file(&target_path);
        return Err(AppError::Other(
            "SHA-256 verification failed. The downloaded update was removed for safety.".to_string(),
        ));
    }

    let _ = app.emit(
        "update-download-progress",
        UpdateProgressPayload {
            downloaded_bytes: downloaded,
            total_bytes,
            percent: Some(100.0),
            stage: "complete".to_string(),
            message: "Download complete.".to_string(),
        },
    );

    Ok(UpdateDownloadResult {
        file_path: target_path.to_string_lossy().to_string(),
        verified_sha256,
        computed_sha256,
        size_bytes: downloaded,
    })
}

pub fn launch_update_installer(file_path: &str) -> AppResult<()> {
    let path = PathBuf::from(file_path);
    if !path.exists() {
        return Err(AppError::NotFound(format!(
            "Update installer not found: {file_path}"
        )));
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !matches!(ext.as_str(), "dmg" | "pkg" | "msi" | "exe") {
        return Err(AppError::Validation(format!(
            "Unsupported update installer extension: .{ext}"
        )));
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| AppError::Other(format!("Failed to open macOS update: {e}")))?;
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        let path_str = path.to_string_lossy().to_string();
        if ext == "msi" {
            Command::new("msiexec")
                .args(["/i", path_str.as_str()])
                .spawn()
                .map_err(|e| AppError::Other(format!("Failed to launch MSI update: {e}")))?;
        } else {
            Command::new("cmd")
                .args(["/C", "start", "", path_str.as_str()])
                .spawn()
                .map_err(|e| AppError::Other(format!("Failed to launch update installer: {e}")))?;
        }
        Ok(())
    }

    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let _ = path;
        Err(AppError::Other(
            "Please download the latest release manually from GitHub.".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_tags_accurately() {
        assert!(is_newer("v1.0.1", "1.0.0"));
        assert!(is_newer("1.2.0", "1.1.9"));
        assert!(is_newer("2.0.0", "1.99.99"));
        assert!(!is_newer("v1.0.0", "1.0.0"));
        assert!(!is_newer("0.9.5", "1.0.0"));
    }
}
