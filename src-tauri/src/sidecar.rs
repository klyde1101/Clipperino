use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};
use tokio::process::Command;

use crate::models::{SidecarStatus, YtDlpUpdateInfo};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Resolves a Windows system executable directly from `%SystemRoot%\System32`
/// to prevent CWD/application-directory binary planting.
pub fn resolve_system32_binary(exe_name: &str) -> PathBuf {
    #[cfg(windows)]
    {
        let sys_root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        sys_root.join("System32").join(exe_name)
    }
    #[cfg(not(windows))]
    {
        PathBuf::from(exe_name)
    }
}

/// Creates an async tokio Command configured to hide console windows on Windows.
pub fn hidden_command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Resolves a bundled sidecar strictly inside Clipperino's own directories (never `PATH`).
pub fn resolve_bundled_sidecar_path(app: &AppHandle, base_name: &str) -> Option<PathBuf> {
    let triple = if cfg!(target_arch = "aarch64") {
        "aarch64-pc-windows-msvc"
    } else {
        "x86_64-pc-windows-msvc"
    };

    let exe_name = format!("{base_name}.exe");
    let triple_name = format!("{base_name}-{triple}.exe");

    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(exe_dir) = current_exe.parent() {
            candidates.push(exe_dir.join(&exe_name));
            candidates.push(exe_dir.join(&triple_name));
            candidates.push(exe_dir.join("binaries").join(&triple_name));
            candidates.push(exe_dir.join("binaries").join(&exe_name));
        }
    }

    if let Ok(res_dir) = app.path().resource_dir() {
        candidates.push(res_dir.join(&exe_name));
        candidates.push(res_dir.join(&triple_name));
        candidates.push(res_dir.join("binaries").join(&triple_name));
        candidates.push(res_dir.join("binaries").join(&exe_name));
    }

    // Dev fallback relative to src-tauri manifest directory
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    candidates.push(manifest_dir.join("binaries").join(&triple_name));
    candidates.push(manifest_dir.join("binaries").join(&exe_name));

    for path in candidates {
        if path.is_file() {
            return Some(path);
        }
    }

    None
}

/// Resolves a bundled sidecar binary (`yt-dlp` or `ffmpeg`) across dev and production layouts.
pub fn resolve_sidecar_path(app: &AppHandle, base_name: &str) -> Option<PathBuf> {
    if let Some(bundled) = resolve_bundled_sidecar_path(app, base_name) {
        return Some(bundled);
    }

    let exe_name = format!("{base_name}.exe");
    // Fallback to PATH lookup for read-only invocation
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let p = dir.join(&exe_name);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    None
}

/// Checks once per process whether a `node` executable is available on `PATH`
/// so `--js-runtimes node` is only passed to `yt-dlp` when Node.js is actually installed.
pub fn has_node_runtime() -> bool {
    static HAS_NODE: OnceLock<bool> = OnceLock::new();
    *HAS_NODE.get_or_init(|| {
        let bin_name = if cfg!(windows) { "node.exe" } else { "node" };
        if let Ok(path_env) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path_env) {
                if dir.join(bin_name).is_file() {
                    return true;
                }
            }
        }
        false
    })
}

/// Kills an entire Windows process tree (yt-dlp + any spawned ffmpeg child processes) without flashing a console.
pub async fn kill_process_tree(pid: u32) {
    #[cfg(windows)]
    {
        let taskkill = resolve_system32_binary("taskkill.exe");
        let mut cmd = Command::new(&taskkill);
        cmd.args(["/F", "/T", "/PID", &pid.to_string()]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.output().await;
    }

    #[cfg(not(windows))]
    {
        let _ = Command::new("kill")
            .args(["-9", &pid.to_string()])
            .output()
            .await;
    }
}

/// Synchronous fallback for terminating a process tree during app teardown (`RunEvent::Exit`).
pub fn kill_process_tree_sync(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let taskkill = resolve_system32_binary("taskkill.exe");
        let mut cmd = std::process::Command::new(&taskkill);
        cmd.args(["/F", "/T", "/PID", &pid.to_string()]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.output();
    }

    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .output();
    }
}

/// Inspects both sidecars and returns readiness, resolved paths, and version strings.
pub async fn check_sidecars(app: &AppHandle) -> SidecarStatus {
    let yt_path = resolve_sidecar_path(app, "yt-dlp");
    let ff_path = resolve_sidecar_path(app, "ffmpeg");

    let (yt_ready, yt_ver) = match &yt_path {
        Some(p) => match hidden_command(p).arg("--version").output().await {
            Ok(out) if out.status.success() => (
                true,
                String::from_utf8_lossy(&out.stdout).trim().to_string(),
            ),
            _ => (false, "Unreachable".to_string()),
        },
        None => (false, "Missing".to_string()),
    };

    let (ff_ready, ff_ver) = match &ff_path {
        Some(p) => match hidden_command(p).arg("-version").output().await {
            Ok(out) if out.status.success() => {
                let first_line = String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .next()
                    .unwrap_or("ffmpeg")
                    .to_string();
                let short = first_line
                    .split_whitespace()
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" ");
                (true, short)
            }
            _ => (false, "Unreachable".to_string()),
        },
        None => (false, "Missing".to_string()),
    };

    SidecarStatus {
        yt_dlp_ready: yt_ready,
        yt_dlp_path: yt_path
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default(),
        yt_dlp_version: yt_ver,
        ffmpeg_ready: ff_ready,
        ffmpeg_path: ff_path
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default(),
        ffmpeg_version: ff_ver,
    }
}

/// Parses a `SHA2-256SUMS` manifest and returns the 64-char lowercase hex digest for `filename`.
pub fn parse_sha256sums(manifest: &str, filename: &str) -> Option<String> {
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if name == filename && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Computes SHA-256 hex digest using bounded 64 KiB streaming reads (constant memory).
pub fn sha256_file_hex(path: &Path) -> Result<String, String> {
    let file =
        std::fs::File::open(path).map_err(|e| format!("Failed to open file for SHA-256: {e}"))?;
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Failed to read file for SHA-256: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

/// Runs streaming SHA-256 verification on Tokio's blocking pool so async workers never stall.
pub async fn sha256_file_hex_async(path: PathBuf) -> Result<String, String> {
    tokio::task::spawn_blocking(move || sha256_file_hex(&path))
        .await
        .map_err(|e| format!("SHA-256 worker panicked: {e}"))?
}

fn is_valid_release_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= 32
        && !tag.starts_with('-')
        && tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

async fn check_yt_dlp_update_for_path(yt_path: &Path) -> Result<YtDlpUpdateInfo, String> {
    let current_version = match hidden_command(yt_path).arg("--version").output().await {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        _ => "unknown".to_string(),
    };

    let curl_bin = resolve_system32_binary("curl.exe");
    let mut curl = hidden_command(&curl_bin);
    curl.args([
        "-fsSL",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--max-filesize",
        "1048576",
        "--max-time",
        "15",
        "-H",
        "User-Agent: Clipperino",
        "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest",
    ]);

    let out = curl
        .output()
        .await
        .map_err(|e| format!("Failed to check yt-dlp releases: {e}"))?;

    if !out.status.success() {
        return Err("Could not reach GitHub Releases API for yt-dlp.".to_string());
    }

    let json: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("Invalid GitHub API response: {e}"))?;
    let latest_version = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    if !is_valid_release_tag(&latest_version) {
        return Err("Could not parse valid latest yt-dlp version tag.".to_string());
    }

    let update_available = current_version != latest_version;
    let message = if update_available {
        format!("Update available: {current_version} -> {latest_version}")
    } else {
        format!("yt-dlp is up to date ({current_version}).")
    };

    Ok(YtDlpUpdateInfo {
        current_version,
        latest_version,
        update_available,
        updated: false,
        message,
    })
}

/// Checks GitHub Releases for the latest yt-dlp version using System32 curl.exe.
pub async fn check_yt_dlp_update(app: &AppHandle) -> Result<YtDlpUpdateInfo, String> {
    let yt_path = resolve_sidecar_path(app, "yt-dlp")
        .ok_or_else(|| "yt-dlp sidecar binary not found.".to_string())?;
    check_yt_dlp_update_for_path(&yt_path).await
}

/// Downloads the latest yt-dlp.exe to a temp file, verifies its SHA-256 digest against
/// GitHub's `SHA2-256SUMS` before executing or replacing, and only updates bundled sidecars.
pub async fn update_yt_dlp_sidecar(app: &AppHandle) -> Result<YtDlpUpdateInfo, String> {
    let yt_path = resolve_bundled_sidecar_path(app, "yt-dlp").ok_or_else(|| {
        "Refusing to update external PATH yt-dlp; bundled sidecar not found.".to_string()
    })?;

    // Check version against the exact bundled sidecar we intend to replace
    let check = check_yt_dlp_update_for_path(&yt_path).await?;
    if !check.update_available {
        return Ok(check);
    }

    let tag = &check.latest_version;
    let curl_bin = resolve_system32_binary("curl.exe");

    // 1. Fetch official SHA2-256SUMS for the exact release tag (HTTPS-only redirects, 1 MiB cap)
    let sums_url = format!("https://github.com/yt-dlp/yt-dlp/releases/download/{tag}/SHA2-256SUMS");
    let sums_out = hidden_command(&curl_bin)
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-filesize",
            "1048576",
            "--max-time",
            "20",
            &sums_url,
        ])
        .output()
        .await
        .map_err(|e| format!("Failed to fetch yt-dlp SHA2-256SUMS: {e}"))?;

    if !sums_out.status.success() {
        return Err("Could not download official SHA2-256SUMS for yt-dlp verification.".to_string());
    }
    let sums_text = String::from_utf8_lossy(&sums_out.stdout);
    let expected_hash = parse_sha256sums(&sums_text, "yt-dlp.exe")
        .ok_or_else(|| "SHA2-256SUMS did not contain a valid digest for yt-dlp.exe.".to_string())?;

    // 2. Download directly into bundled sidecar's own directory (never world-writable %TEMP% to prevent TOCTOU)
    let parent_dir = yt_path
        .parent()
        .ok_or_else(|| "Invalid bundled sidecar path.".to_string())?;
    let swap_id = uuid::Uuid::new_v4();
    let staged_new = parent_dir.join(format!("yt-dlp-new-{swap_id}.exe"));
    let backup_old = parent_dir.join(format!("yt-dlp-bak-{swap_id}.exe"));

    let bin_url = format!("https://github.com/yt-dlp/yt-dlp/releases/download/{tag}/yt-dlp.exe");
    let mut curl = hidden_command(&curl_bin);
    curl.args([
        "-fL",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--max-filesize",
        "104857600",
        "--retry",
        "2",
        "--max-time",
        "120",
        &bin_url,
        "-o",
    ]);
    curl.arg(&staged_new);

    let dl = curl
        .output()
        .await
        .map_err(|e| {
            let _ = std::fs::remove_file(&staged_new);
            format!("Failed to download yt-dlp update: {e}")
        })?;

    if !dl.status.success() {
        let _ = tokio::fs::remove_file(&staged_new).await;
        return Err("Failed to download latest yt-dlp.exe from GitHub.".to_string());
    }

    // 3. Verify SHA-256 hash via streaming blocking worker BEFORE executing or swapping
    let actual_hash = match sha256_file_hex_async(staged_new.clone()).await {
        Ok(h) => h,
        Err(e) => {
            let _ = tokio::fs::remove_file(&staged_new).await;
            return Err(e);
        }
    };
    if actual_hash != expected_hash {
        let _ = tokio::fs::remove_file(&staged_new).await;
        return Err("SHA-256 verification failed for downloaded yt-dlp.exe; update aborted.".to_string());
    }

    // 4. Verify downloaded executable runs cleanly in the same private directory
    let ver_out = hidden_command(&staged_new)
        .arg("--version")
        .output()
        .await
        .map_err(|e| {
            let _ = std::fs::remove_file(&staged_new);
            format!("Downloaded yt-dlp failed verification: {e}")
        })?;

    if !ver_out.status.success() {
        let _ = tokio::fs::remove_file(&staged_new).await;
        return Err("Downloaded yt-dlp binary failed self-check.".to_string());
    }
    let verified_ver = String::from_utf8_lossy(&ver_out.stdout).trim().to_string();

    // 5. Swap atomically in-place with rollback on error
    if let Err(e) = tokio::fs::rename(&yt_path, &backup_old).await {
        let _ = tokio::fs::remove_file(&staged_new).await;
        return Err(format!(
            "Failed to replace yt-dlp sidecar (stop active downloads or check permissions): {e}"
        ));
    }

    if let Err(e) = tokio::fs::rename(&staged_new, &yt_path).await {
        let _ = tokio::fs::rename(&backup_old, &yt_path).await;
        let _ = tokio::fs::remove_file(&staged_new).await;
        return Err(format!("Failed to finalize yt-dlp sidecar swap: {e}"));
    }

    let _ = tokio::fs::remove_file(&backup_old).await;

    Ok(YtDlpUpdateInfo {
        current_version: verified_ver.clone(),
        latest_version: verified_ver.clone(),
        update_available: false,
        updated: true,
        message: format!("Updated yt-dlp to {verified_ver} (SHA-256 verified)."),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_system32_absolute_path() {
        let p = resolve_system32_binary("taskkill.exe");
        #[cfg(windows)]
        {
            assert!(p.is_absolute());
            let lower = p.to_string_lossy().to_ascii_lowercase();
            assert!(lower.ends_with(r"\system32\taskkill.exe"));
        }
    }

    #[test]
    fn parses_sha256sums_manifest() {
        let sample = "\
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  yt-dlp
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  *yt-dlp.exe
not-a-hash  yt-dlp_x86.exe
";
        assert_eq!(
            parse_sha256sums(sample, "yt-dlp.exe").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(parse_sha256sums(sample, "yt-dlp_x86.exe"), None);
        assert_eq!(parse_sha256sums(sample, "missing.exe"), None);
    }

    #[test]
    fn validates_release_tags() {
        assert!(is_valid_release_tag("2026.12.06"));
        assert!(!is_valid_release_tag(""));
        assert!(!is_valid_release_tag("../evil"));
        assert!(!is_valid_release_tag("--flag"));
    }

    #[test]
    fn streams_sha256_across_multiple_64k_chunks() {
        let f = std::env::temp_dir().join(format!(
            "clipperino-stream-sha-{}.bin",
            uuid::Uuid::new_v4()
        ));
        let payload = vec![0x5Au8; 150_000];
        std::fs::write(&f, &payload).unwrap();

        let streamed = sha256_file_hex(&f).unwrap();
        let expected_digest = Sha256::digest(&payload);
        let mut expected_hex = String::with_capacity(64);
        for b in expected_digest {
            use std::fmt::Write;
            let _ = write!(&mut expected_hex, "{b:02x}");
        }
        assert_eq!(streamed, expected_hex);
        let _ = std::fs::remove_file(&f);
    }
}
