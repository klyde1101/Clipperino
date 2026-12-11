use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};
use tokio::process::Command;

use crate::models::{AppSettings, CookieMode};

pub fn default_output_dir(app: &AppHandle) -> PathBuf {
    if let Ok(dl) = app.path().download_dir() {
        return dl.join("Clipperino");
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("Downloads")
}

fn settings_file_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("Failed to resolve app config dir: {e}"))?;
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create config dir: {e}"))?;
    Ok(dir.join("settings.json"))
}

/// Sanitizes a 6-digit hex color string (`#RRGGBB`), falling back to `default_hex`.
pub fn sanitize_hex_color(raw: &str, default_hex: &str) -> String {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("#{}", hex.to_ascii_uppercase())
    } else {
        default_hex.to_string()
    }
}

/// Sanitizes a yt-dlp `--limit-rate` value (e.g. `"500K"`, `"2M"`, `"1.5M"`). Empty means unlimited.
pub fn sanitize_speed_limit(raw: &str) -> String {
    let compact: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    if compact.is_empty() {
        return String::new();
    }
    // Strip optional trailing /S or B/S suffix (e.g. "2MB/S" -> "2M")
    let cleaned = compact
        .trim_end_matches("/S")
        .trim_end_matches("B")
        .to_string();
    let (num_part, unit_part) = if let Some(last) = cleaned.chars().last() {
        if matches!(last, 'K' | 'M' | 'G') {
            (&cleaned[..cleaned.len() - 1], Some(last))
        } else {
            (cleaned.as_str(), None)
        }
    } else {
        return String::new();
    };
    let Ok(val) = num_part.parse::<f64>() else {
        return String::new();
    };
    if !val.is_finite() || val <= 0.0 {
        return String::new();
    }
    match unit_part {
        Some(u) => format!("{num_part}{u}"),
        None => format!("{num_part}K"),
    }
}

pub fn load_settings(app: &AppHandle) -> AppSettings {
    let mut defaults = AppSettings::default();
    defaults.output_dir = default_output_dir(app).to_string_lossy().to_string();

    let Ok(path) = settings_file_path(app) else {
        return defaults;
    };

    let Ok(raw) = fs::read_to_string(&path) else {
        return defaults;
    };

    match serde_json::from_str::<AppSettings>(&raw) {
        Ok(mut loaded) => {
            loaded.max_concurrency = loaded.max_concurrency.clamp(1, 8);
            loaded.max_file_size_gb = loaded.max_file_size_gb.min(256);
            loaded.speed_limit = sanitize_speed_limit(&loaded.speed_limit);
            if loaded.output_dir.trim().is_empty() {
                loaded.output_dir = defaults.output_dir;
            }
            if loaded.theme != "dark" && loaded.theme != "light" {
                loaded.theme = "dark".to_string();
            }
            if loaded.color_preset.trim().is_empty() {
                loaded.color_preset = "swiss-vermilion".to_string();
            }
            loaded.custom_accent = sanitize_hex_color(&loaded.custom_accent, "#FF4522");
            loaded.custom_canvas = sanitize_hex_color(&loaded.custom_canvas, "#0E0E0E");
            loaded.custom_surface = sanitize_hex_color(&loaded.custom_surface, "#171717");
            loaded
        }
        Err(_) => defaults,
    }
}

/// Validates a Netscape cookie file path before passing it to `yt-dlp --cookies`.
pub fn validate_cookie_file_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.starts_with('-') || trimmed.chars().any(|c| c.is_control()) {
        return Err("Invalid cookies file path.".to_string());
    }
    Ok(trimmed.to_string())
}

pub fn save_settings(app: &AppHandle, settings: &AppSettings) -> Result<AppSettings, String> {
    let mut sanitized = settings.clone();
    sanitized.max_concurrency = sanitized.max_concurrency.clamp(1, 8);
    sanitized.max_file_size_gb = sanitized.max_file_size_gb.min(256);
    sanitized.speed_limit = sanitize_speed_limit(&sanitized.speed_limit);
    sanitized.cookie_file_path = validate_cookie_file_path(&sanitized.cookie_file_path)?;
    if sanitized.output_dir.trim().is_empty() {
        sanitized.output_dir = default_output_dir(app).to_string_lossy().to_string();
    } else if sanitized.output_dir.chars().any(|c| c.is_control()) {
        return Err("Invalid output directory path.".to_string());
    }
    if sanitized.theme != "dark" && sanitized.theme != "light" {
        sanitized.theme = "dark".to_string();
    }
    if sanitized.color_preset.trim().is_empty() {
        sanitized.color_preset = "swiss-vermilion".to_string();
    }
    sanitized.custom_accent = sanitize_hex_color(&sanitized.custom_accent, "#FF4522");
    sanitized.custom_canvas = sanitize_hex_color(&sanitized.custom_canvas, "#0E0E0E");
    sanitized.custom_surface = sanitize_hex_color(&sanitized.custom_surface, "#171717");

    let path = settings_file_path(app)?;
    let json = serde_json::to_string_pretty(&sanitized)
        .map_err(|e| format!("Failed to serialize settings: {e}"))?;

    // Atomic temp-file + rename so a crash mid-write never corrupts settings.json
    let tmp_path = path.with_extension(format!("json.{}.tmp", uuid::Uuid::new_v4()));
    fs::write(&tmp_path, &json).map_err(|e| format!("Failed to write temp settings: {e}"))?;
    if let Err(rename_err) = fs::rename(&tmp_path, &path) {
        // On Windows, fs::rename may fail if target exists across older filesystems; replace safely
        let _ = fs::remove_file(&path);
        if let Err(e) = fs::rename(&tmp_path, &path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("Failed to save settings ({rename_err}): {e}"));
        }
    }
    Ok(sanitized)
}

/// Returns optional browser cookie or cookies.txt CLI arguments for yt-dlp.
pub fn cookie_args(settings: &AppSettings) -> Vec<String> {
    match settings.cookie_mode {
        CookieMode::None => Vec::new(),
        CookieMode::Browser => vec![
            "--cookies-from-browser".to_string(),
            settings.cookie_browser.as_yt_dlp_arg().to_string(),
        ],
        CookieMode::File => {
            let Ok(trimmed) = validate_cookie_file_path(&settings.cookie_file_path) else {
                return Vec::new();
            };
            if trimmed.is_empty() || !Path::new(&trimmed).is_file() {
                Vec::new()
            } else {
                vec!["--cookies".to_string(), trimmed]
            }
        }
    }
}

/// Appends optional browser cookie or cookies.txt arguments to a yt-dlp Command.
#[allow(dead_code)]
pub fn apply_cookie_args(cmd: &mut Command, settings: &AppSettings) {
    cmd.args(cookie_args(settings));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_speed_limits() {
        assert_eq!(sanitize_speed_limit(""), "");
        assert_eq!(sanitize_speed_limit("500K"), "500K");
        assert_eq!(sanitize_speed_limit("2 mb/s"), "2M");
        assert_eq!(sanitize_speed_limit("1.5M"), "1.5M");
        assert_eq!(sanitize_speed_limit("750"), "750K");
        assert_eq!(sanitize_speed_limit("-5M"), "");
        assert_eq!(sanitize_speed_limit("abc"), "");
    }

    #[test]
    fn sanitizes_hex_colors() {
        assert_eq!(sanitize_hex_color("#ff4522", "#000000"), "#FF4522");
        assert_eq!(sanitize_hex_color("1877f2", "#000000"), "#1877F2");
        assert_eq!(sanitize_hex_color("not-a-color", "#FF4522"), "#FF4522");
    }

    #[test]
    fn cookie_args_rejects_flag_injection_and_missing_files() {
        let mut s = AppSettings::default();
        s.cookie_mode = CookieMode::File;
        s.cookie_file_path = "--exec=calc".to_string();
        assert!(cookie_args(&s).is_empty());

        s.cookie_file_path = "C:\\nonexistent\\cookies.txt".to_string();
        assert!(cookie_args(&s).is_empty());

        let tmp = std::env::temp_dir().join(format!("clipperino-ck-{}.txt", uuid::Uuid::new_v4()));
        std::fs::write(&tmp, "# Netscape HTTP Cookie File\n").unwrap();
        s.cookie_file_path = tmp.to_string_lossy().to_string();
        assert_eq!(
            cookie_args(&s),
            vec!["--cookies".to_string(), s.cookie_file_path.clone()]
        );
        let _ = std::fs::remove_file(&tmp);
    }
}
