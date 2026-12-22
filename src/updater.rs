use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{mpsc::Sender, Arc};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use eframe::egui;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_REPO: &str = "pintoan-olympus1/ToolManagementSys";
pub const GITHUB_RELEASES_WEB_URL: &str =
    "https://github.com/pintoan-olympus1/ToolManagementSys/releases";
const GITHUB_LATEST_API_URL: &str =
    "https://api.github.com/repos/pintoan-olympus1/ToolManagementSys/releases/latest";
const TARGET_EXE_ASSET_NAME: &str = "jigs-and-tools.exe";
const CHECKSUMS_ASSET_NAME: &str = "SHA256SUMS.txt";
const MIN_EXE_SIZE_BYTES: u64 = 1024 * 1024;
const DOWNLOAD_CHUNK_SIZE: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub struct ReleaseAssetInfo {
    pub name: String,
    pub size: u64,
    pub browser_download_url: String,
    pub api_url: String,
}

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub title: String,
    pub body: String,
    pub published_at: String,
    pub html_url: String,
    pub exe_asset: ReleaseAssetInfo,
    pub checksums_asset: Option<ReleaseAssetInfo>,
}

#[derive(Debug)]
pub enum UpdaterEvent {
    CheckFinished(Result<Option<ReleaseInfo>, String>),
    DownloadProgress {
        downloaded_bytes: u64,
        total_bytes: u64,
        status_text: String,
    },
    ReadyToRestart {
        new_version: String,
        staged_path: PathBuf,
    },
    InstallFailed(String),
}

#[derive(Debug, Clone)]
pub enum UpdaterUiState {
    Idle,
    Checking,
    UpToDate {
        checked_at: String,
    },
    UpdateAvailable(ReleaseInfo),
    Downloading {
        release: ReleaseInfo,
        downloaded_bytes: u64,
        total_bytes: u64,
        status_text: String,
    },
    Installing {
        version: String,
    },
    Error(String),
}

#[derive(Debug, Deserialize)]
struct GhReleaseResponse {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<GhAssetResponse>,
}

#[derive(Debug, Deserialize)]
struct GhAssetResponse {
    name: String,
    #[serde(default)]
    size: u64,
    browser_download_url: String,
    url: String,
}

/// Removes temporary files left over from a previous self-update.
pub fn cleanup_old_executable(app_data_dir: &Path) {
    if let Ok(exe_path) = std::env::current_exe() {
        let old_exe = exe_path.with_extension("exe.old");
        let staged = exe_path.with_extension("exe.download");
        let _ = fs::remove_file(old_exe);
        let _ = fs::remove_file(staged);
    }
    let _ = fs::remove_file(app_data_dir.join("apply_update.cmd"));
}

/// Parses a Git tag or Cargo version string (e.g. `v0.2.0`, `V1.0.0`, `release-0.3.1`, `0.1.0`).
pub fn parse_version_tag(raw: &str) -> Result<Version> {
    let trimmed = raw.trim();
    let without_release = trimmed
        .strip_prefix("release-")
        .or_else(|| trimmed.strip_prefix("RELEASE-"))
        .unwrap_or(trimmed);
    let cleaned = without_release
        .strip_prefix('v')
        .or_else(|| without_release.strip_prefix('V'))
        .unwrap_or(without_release);
    Version::parse(cleaned).with_context(|| format!("Invalid semantic version: '{}'", raw))
}

/// Returns `true` if `latest_tag` represents a strictly newer version than `current`.
pub fn is_newer_version(current: &str, latest_tag: &str) -> Result<bool> {
    Ok(parse_version_tag(latest_tag)? > parse_version_tag(current)?)
}

/// Extracts the expected lowercase SHA-256 hex digest for `asset_name` from a `SHA256SUMS.txt` file.
pub fn parse_sha256_for_asset(checksums_text: &str, asset_name: &str) -> Option<String> {
    for raw_line in checksums_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(2, char::is_whitespace);
        let hash = parts.next()?.trim();
        let rest = parts.next()?.trim();
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let candidate = rest
            .trim_start_matches('*')
            .trim_start_matches("./")
            .trim_start_matches(".\\")
            .trim();
        if candidate.eq_ignore_ascii_case(asset_name) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn user_agent() -> String {
    format!("jigs-and-tools-updater/{}", CURRENT_VERSION)
}

fn build_http_agent_with_proxy(proxy_url: Option<&str>) -> Result<ureq::Agent> {
    let tls = ureq::native_tls::TlsConnector::new()
        .context("Failed to initialize system TLS connector")?;

    let mut builder = ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60));

    if let Some(raw_proxy) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        let proxy = ureq::Proxy::new(raw_proxy)
            .with_context(|| format!("Invalid proxy URL configured: '{}'", raw_proxy))?;
        builder = builder.proxy(proxy);
    }

    Ok(builder.build())
}

fn build_http_agent() -> Result<ureq::Agent> {
    let proxy_env = std::env::var("HTTPS_PROXY")
        .or_else(|_| std::env::var("https_proxy"))
        .or_else(|_| std::env::var("HTTP_PROXY"))
        .or_else(|_| std::env::var("http_proxy"))
        .ok();

    build_http_agent_with_proxy(proxy_env.as_deref())
}

fn normalize_token(token: Option<String>) -> Option<String> {
    token.map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

fn format_ureq_error(err: ureq::Error, context_label: &str) -> String {
    match err {
        ureq::Error::Status(404, _) => {
            "No published release found on GitHub yet (or repository is private — configure a read-only GitHub token below if private).".to_string()
        }
        ureq::Error::Status(401, _) => {
            "GitHub authentication failed (HTTP 401). Check your GitHub token in Settings.".to_string()
        }
        ureq::Error::Status(403, resp) => {
            let rate_rem = resp.header("x-ratelimit-remaining").unwrap_or("");
            if rate_rem == "0" {
                "GitHub API rate limit reached (HTTP 403). Try again later or add a GitHub token.".to_string()
            } else {
                "Access denied by GitHub (HTTP 403). Check token permissions or repository visibility.".to_string()
            }
        }
        ureq::Error::Status(code, resp) => {
            format!("{} failed (HTTP {} {}).", context_label, code, resp.status_text())
        }
        ureq::Error::Transport(t) => {
            format!("{} network error: {}", context_label, t)
        }
    }
}

fn to_hex_lower(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{:02x}", b);
    }
    s
}

pub fn spawn_check_for_updates(
    token: Option<String>,
    tx: Sender<UpdaterEvent>,
    ctx: egui::Context,
) {
    let token = normalize_token(token);
    std::thread::spawn(move || {
        let result = check_for_updates_blocking(token.as_deref());
        let _ = tx.send(UpdaterEvent::CheckFinished(result));
        ctx.request_repaint();
    });
}

fn check_for_updates_blocking(token: Option<&str>) -> Result<Option<ReleaseInfo>, String> {
    let agent = build_http_agent().map_err(|e| format!("Failed to initialize HTTP client: {}", e))?;

    let mut req = agent
        .get(GITHUB_LATEST_API_URL)
        .set("User-Agent", &user_agent())
        .set("Accept", "application/vnd.github+json")
        .set("X-GitHub-Api-Version", "2022-11-28");

    if let Some(tok) = token {
        req = req.set("Authorization", &format!("Bearer {}", tok));
    }

    let resp = req
        .call()
        .map_err(|e| format_ureq_error(e, "Checking GitHub releases"))?;

    let body_text = resp
        .into_string()
        .map_err(|e| format!("Failed to read GitHub API response: {}", e))?;

    let parsed: GhReleaseResponse = serde_json::from_str(&body_text)
        .map_err(|e| format!("Failed to parse GitHub release metadata: {}", e))?;

    let newer = is_newer_version(CURRENT_VERSION, &parsed.tag_name)
        .map_err(|e| format!("Could not compare version tags: {}", e))?;

    if !newer {
        return Ok(None);
    }

    let exe_gh = parsed
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(TARGET_EXE_ASSET_NAME))
        .ok_or_else(|| {
            format!(
                "Release {} exists on GitHub, but {} is still uploading or not attached.",
                parsed.tag_name, TARGET_EXE_ASSET_NAME
            )
        })?;

    let checksums_asset = parsed
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(CHECKSUMS_ASSET_NAME))
        .map(|a| ReleaseAssetInfo {
            name: a.name.clone(),
            size: a.size,
            browser_download_url: a.browser_download_url.clone(),
            api_url: a.url.clone(),
        });

    Ok(Some(ReleaseInfo {
        tag_name: parsed.tag_name.clone(),
        title: parsed
            .name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| parsed.tag_name.clone()),
        body: parsed.body.unwrap_or_default(),
        published_at: parsed.published_at.unwrap_or_default(),
        html_url: parsed
            .html_url
            .unwrap_or_else(|| GITHUB_RELEASES_WEB_URL.to_string()),
        exe_asset: ReleaseAssetInfo {
            name: exe_gh.name.clone(),
            size: exe_gh.size,
            browser_download_url: exe_gh.browser_download_url.clone(),
            api_url: exe_gh.url.clone(),
        },
        checksums_asset,
    }))
}

pub fn spawn_download_update(
    release: ReleaseInfo,
    token: Option<String>,
    tx: Sender<UpdaterEvent>,
    ctx: egui::Context,
) {
    let token = normalize_token(token);
    std::thread::spawn(move || {
        match download_update_blocking(&release, token.as_deref(), &tx, &ctx) {
            Ok(staged_path) => {
                let _ = tx.send(UpdaterEvent::ReadyToRestart {
                    new_version: release.tag_name,
                    staged_path,
                });
            }
            Err(err) => {
                let _ = tx.send(UpdaterEvent::InstallFailed(err));
            }
        }
        ctx.request_repaint();
    });
}

fn fetch_asset_response(
    agent: &ureq::Agent,
    asset: &ReleaseAssetInfo,
    token: Option<&str>,
    context_label: &str,
) -> Result<ureq::Response, String> {
    let mut req = if let Some(tok) = token {
        agent
            .get(&asset.api_url)
            .set("Accept", "application/octet-stream")
            .set("Authorization", &format!("Bearer {}", tok))
    } else {
        agent.get(&asset.browser_download_url)
    };
    req = req.set("User-Agent", &user_agent());
    req.call().map_err(|e| format_ureq_error(e, context_label))
}

fn download_update_blocking(
    release: &ReleaseInfo,
    token: Option<&str>,
    tx: &Sender<UpdaterEvent>,
    ctx: &egui::Context,
) -> Result<PathBuf, String> {
    let current_exe =
        std::env::current_exe().map_err(|e| format!("Cannot locate current executable: {}", e))?;
    let staged_path = current_exe.with_extension("exe.download");

    let agent = build_http_agent().map_err(|e| format!("Failed to initialize HTTP client: {}", e))?;

    // Optional SHA-256 verification file
    let mut expected_sha256: Option<String> = None;
    if let Some(ref cs_asset) = release.checksums_asset {
        let _ = tx.send(UpdaterEvent::DownloadProgress {
            downloaded_bytes: 0,
            total_bytes: release.exe_asset.size,
            status_text: "Fetching SHA256SUMS.txt...".to_string(),
        });
        ctx.request_repaint();

        if let Ok(resp) = fetch_asset_response(&agent, cs_asset, token, "Downloading checksums") {
            if let Ok(text) = resp.into_string() {
                expected_sha256 = parse_sha256_for_asset(&text, TARGET_EXE_ASSET_NAME);
            }
        }
    }

    let _ = tx.send(UpdaterEvent::DownloadProgress {
        downloaded_bytes: 0,
        total_bytes: release.exe_asset.size,
        status_text: format!("Downloading {}...", release.exe_asset.name),
    });
    ctx.request_repaint();

    let resp = fetch_asset_response(&agent, &release.exe_asset, token, "Downloading update")?;
    let total_bytes = if release.exe_asset.size > 0 {
        release.exe_asset.size
    } else {
        resp.header("Content-Length")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0)
    };

    let _ = fs::remove_file(&staged_path);
    let file = File::create(&staged_path)
        .map_err(|e| format!("Failed to create staging file {:?}: {}", staged_path, e))?;
    let mut writer = BufWriter::new(file);
    let mut reader = resp.into_reader();
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; DOWNLOAD_CHUNK_SIZE];
    let mut downloaded: u64 = 0;
    let mut header_bytes = [0u8; 2];
    let mut header_len: usize = 0;
    let mut last_reported: u64 = 0;

    loop {
        let n = reader.read(&mut buf).map_err(|e| {
            let _ = fs::remove_file(&staged_path);
            format!("Network read error while downloading update: {}", e)
        })?;
        if n == 0 {
            break;
        }
        if header_len < 2 {
            let take = (2 - header_len).min(n);
            header_bytes[header_len..header_len + take].copy_from_slice(&buf[..take]);
            header_len += take;
        }
        writer.write_all(&buf[..n]).map_err(|e| {
            let _ = fs::remove_file(&staged_path);
            format!("Failed to write update file: {}", e)
        })?;
        hasher.update(&buf[..n]);
        downloaded += n as u64;

        if downloaded - last_reported >= 128 * 1024 || (total_bytes > 0 && downloaded >= total_bytes)
        {
            last_reported = downloaded;
            let _ = tx.send(UpdaterEvent::DownloadProgress {
                downloaded_bytes: downloaded,
                total_bytes,
                status_text: format!("Downloading {}...", release.exe_asset.name),
            });
            ctx.request_repaint();
        }
    }

    writer.flush().map_err(|e| {
        let _ = fs::remove_file(&staged_path);
        format!("Failed to flush update file: {}", e)
    })?;
    drop(writer);

    let _ = tx.send(UpdaterEvent::DownloadProgress {
        downloaded_bytes: downloaded,
        total_bytes,
        status_text: "Verifying downloaded binary...".to_string(),
    });
    ctx.request_repaint();

    if header_len < 2 || &header_bytes != b"MZ" {
        let _ = fs::remove_file(&staged_path);
        return Err("Downloaded file is not a valid Windows executable (missing MZ header).".to_string());
    }

    if downloaded < MIN_EXE_SIZE_BYTES {
        let _ = fs::remove_file(&staged_path);
        return Err(format!(
            "Downloaded file is unexpectedly small ({} bytes). Update aborted.",
            downloaded
        ));
    }

    if release.exe_asset.size > 0 && downloaded != release.exe_asset.size {
        let _ = fs::remove_file(&staged_path);
        return Err(format!(
            "Download size mismatch (expected {} bytes, got {} bytes).",
            release.exe_asset.size, downloaded
        ));
    }

    if let Some(expected) = expected_sha256 {
        let actual = to_hex_lower(&hasher.finalize());
        if actual != expected {
            let _ = fs::remove_file(&staged_path);
            return Err(format!(
                "SHA-256 verification failed!\nExpected: {}\nGot:      {}",
                expected, actual
            ));
        }
    }

    Ok(staged_path)
}

/// Replaces the running executable with `staged_path` and spawns a detached Windows helper to relaunch it.
pub fn apply_staged_update_and_spawn_restart(staged_path: &Path, app_data_dir: &Path) -> Result<()> {
    let current_exe = std::env::current_exe().context("Cannot locate current executable")?;
    let old_exe = current_exe.with_extension("exe.old");
    let _ = fs::remove_file(&old_exe);

    #[cfg(windows)]
    let create_no_window = 0x0800_0000u32;

    match fs::rename(&current_exe, &old_exe) {
        Ok(()) => {
            if let Err(e) = fs::rename(staged_path, &current_exe) {
                // Roll back so the original executable remains intact
                let _ = fs::rename(&old_exe, &current_exe);
                bail!("Failed to move new executable into place: {}", e);
            }

            let mut cmd = Command::new("cmd.exe");
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(create_no_window);
                cmd.raw_arg(format!(
                    "/C \"ping 127.0.0.1 -n 2 > nul & del /F /Q \"{}\" > nul 2>&1 & start \"\" \"{}\"\"",
                    old_exe.display(),
                    current_exe.display()
                ));
            }
            #[cfg(not(windows))]
            {
                let _ = &mut cmd;
            }
            cmd.spawn()
                .context("Update applied, but failed to schedule automatic restart")?;
        }
        Err(_) => {
            // Fallback for transient OneDrive / antivirus file locks: swap after process exits
            fs::create_dir_all(app_data_dir)
                .with_context(|| format!("Failed to create directory {:?}", app_data_dir))?;
            let script_path = app_data_dir.join("apply_update.cmd");
            let script = format!(
                "@echo off\r\n\
                 ping 127.0.0.1 -n 3 > nul\r\n\
                 set /a retries=0\r\n\
                 :retry\r\n\
                 move /Y \"{staged}\" \"{current}\" > nul 2>&1\r\n\
                 if errorlevel 1 (\r\n\
                     set /a retries+=1\r\n\
                     if %retries% LSS 10 (\r\n\
                         ping 127.0.0.1 -n 2 > nul\r\n\
                         goto retry\r\n\
                     )\r\n\
                     exit /b 1\r\n\
                 )\r\n\
                 start \"\" \"{current}\"\r\n\
                 del /F /Q \"%~f0\" > nul 2>&1\r\n",
                staged = staged_path.display(),
                current = current_exe.display()
            );
            fs::write(&script_path, script)
                .with_context(|| format!("Failed to write update helper {:?}", script_path))?;

            let mut cmd = Command::new("cmd.exe");
            cmd.arg("/C").arg(&script_path);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(create_no_window);
            }
            cmd.spawn()
                .context("Failed to spawn post-exit update helper")?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_parsing_and_comparison() -> Result<()> {
        assert_eq!(parse_version_tag("v0.1.0")?, Version::new(0, 1, 0));
        assert_eq!(parse_version_tag("V1.2.3")?, Version::new(1, 2, 3));
        assert_eq!(parse_version_tag("release-0.4.0")?, Version::new(0, 4, 0));
        assert_eq!(parse_version_tag(" 0.1.0 ")?, Version::new(0, 1, 0));

        assert!(!is_newer_version("0.1.0", "v0.1.0")?);
        assert!(is_newer_version("0.1.0", "v0.2.0")?);
        assert!(is_newer_version("0.2.0", "v0.10.0")?);
        assert!(!is_newer_version("0.1.0", "0.0.9")?);
        assert!(is_newer_version("0.1.0", "1.0.0")?);
        Ok(())
    }

    #[test]
    fn test_parse_sha256_for_asset() {
        let h1 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let h2 = "ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789";

        let gnu = format!("{}  jigs-and-tools.exe\n{}  other.zip\n", h1, h2);
        assert_eq!(
            parse_sha256_for_asset(&gnu, "jigs-and-tools.exe").as_deref(),
            Some(h1)
        );

        let crlf_bin = format!("{} *./jigs-and-tools.exe\r\n", h2);
        assert_eq!(
            parse_sha256_for_asset(&crlf_bin, "JIGS-AND-TOOLS.EXE").as_deref(),
            Some(h2.to_ascii_lowercase().as_str())
        );

        assert_eq!(parse_sha256_for_asset(&gnu, "missing.exe"), None);
    }

    #[test]
    fn test_https_agent_has_native_tls_configured() -> Result<()> {
        use std::sync::atomic::{AtomicBool, Ordering};

        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let done = Arc::new(AtomicBool::new(false));
        let done_srv = Arc::clone(&done);

        let server = std::thread::spawn(move || {
            while !done_srv.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.write_all(b"PLAIN HTTP\r\n");
                        let _ = stream.shutdown(std::net::Shutdown::Both);
                        break;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let agent = build_http_agent_with_proxy(None)?;
        let err = agent
            .get(&format!("https://127.0.0.1:{}/", addr.port()))
            .timeout(Duration::from_secs(5))
            .call()
            .expect_err("expected TLS handshake failure against plain socket");

        done.store(true, Ordering::Relaxed);
        let _ = server.join();

        let msg = err.to_string();
        assert!(
            !msg.contains("no TLS backend is configured"),
            "unexpected NoTlsConfig error: {}",
            msg
        );
        if let ureq::Error::Transport(ref t) = err {
            assert_ne!(
                t.kind(),
                ureq::ErrorKind::UnknownScheme,
                "HTTPS scheme should be handled by native-tls: {}",
                t
            );
        }
        Ok(())
    }
}
