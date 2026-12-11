use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use serde_json::Value;
use tauri::AppHandle;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::Mutex;
use url::{Host, Url};

use crate::downloader::{validate_format_id, validate_sub_lang};
use crate::models::{
    AppSettings, AudioFormatOption, MediaAnalysis, SubtitleOption, VideoFormatOption,
};
use crate::sidecar::{has_node_runtime, hidden_command, kill_process_tree, resolve_sidecar_path};

const MAX_ANALYZE_STDOUT_BYTES: usize = 16 * 1024 * 1024;
const MAX_ANALYZE_STDERR_BYTES: usize = 256 * 1024;

pub fn detect_platform(raw_url: &str) -> Option<&'static str> {
    let parsed = Url::parse(raw_url.trim()).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    let clean_host = host.strip_prefix("www.").unwrap_or(&host);

    if clean_host == "youtube.com"
        || clean_host == "youtu.be"
        || clean_host == "m.youtube.com"
        || clean_host == "music.youtube.com"
        || clean_host.ends_with(".youtube.com")
    {
        return Some("youtube");
    }

    if clean_host == "facebook.com"
        || clean_host == "m.facebook.com"
        || clean_host == "fb.watch"
        || clean_host == "web.facebook.com"
        || clean_host.ends_with(".facebook.com")
    {
        return Some("facebook");
    }

    if clean_host == "instagram.com"
        || clean_host == "instagr.am"
        || clean_host.ends_with(".instagram.com")
    {
        return Some("instagram");
    }

    if clean_host == "twitch.tv"
        || clean_host == "m.twitch.tv"
        || clean_host == "clips.twitch.tv"
        || clean_host.ends_with(".twitch.tv")
    {
        return Some("twitch");
    }

    if clean_host == "tiktok.com"
        || clean_host == "m.tiktok.com"
        || clean_host == "vm.tiktok.com"
        || clean_host == "vt.tiktok.com"
        || clean_host.ends_with(".tiktok.com")
    {
        return Some("tiktok");
    }

    if clean_host == "x.com"
        || clean_host == "mobile.x.com"
        || clean_host == "twitter.com"
        || clean_host == "mobile.twitter.com"
        || clean_host == "fxtwitter.com"
        || clean_host == "vxtwitter.com"
        || clean_host == "fixupx.com"
        || clean_host.ends_with(".x.com")
        || clean_host.ends_with(".twitter.com")
    {
        return Some("x");
    }

    if clean_host == "jav.guru" || clean_host.ends_with(".jav.guru") {
        return Some("javguru");
    }

    if clean_host == "pornhub.com"
        || clean_host == "pornhubpremium.com"
        || clean_host.ends_with(".pornhub.com")
    {
        return Some("pornhub");
    }

    if clean_host == "xvideos.com" || clean_host.ends_with(".xvideos.com") {
        return Some("xvideos");
    }

    if clean_host == "xhamster.com" || clean_host.ends_with(".xhamster.com") {
        return Some("xhamster");
    }

    if clean_host == "spankbang.com" || clean_host.ends_with(".spankbang.com") {
        return Some("spankbang");
    }

    if clean_host == "eporner.com" || clean_host.ends_with(".eporner.com") {
        return Some("eporner");
    }

    if clean_host == "sulasok.mom"
        || clean_host.ends_with(".sulasok.mom")
        || clean_host == "sulasokvid.icu"
        || clean_host.ends_with(".sulasokvid.icu")
        || clean_host == "sulasok.tv"
        || clean_host.ends_with(".sulasok.tv")
    {
        return Some("sulasok");
    }

    None
}

fn normalize_vcodec(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("av01") || lower.contains("av1") {
        "AV1".to_string()
    } else if lower.starts_with("vp9") || lower.starts_with("vp09") {
        "VP9".to_string()
    } else if lower.starts_with("vp8") {
        "VP8".to_string()
    } else if lower.starts_with("avc") || lower.contains("h264") || lower.contains("264") {
        "H.264".to_string()
    } else if lower.starts_with("hev") || lower.starts_with("hvc") || lower.contains("hevc") {
        "HEVC".to_string()
    } else if lower == "unknown" || lower.is_empty() {
        "VIDEO".to_string()
    } else {
        raw.split('.').next().unwrap_or(raw).to_ascii_uppercase()
    }
}

fn normalize_acodec(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("opus") {
        "OPUS".to_string()
    } else if lower.starts_with("mp4a") || lower.contains("aac") {
        "AAC".to_string()
    } else if lower.contains("vorbis") {
        "VORBIS".to_string()
    } else if lower.contains("mp3") {
        "MP3".to_string()
    } else if lower.contains("flac") {
        "FLAC".to_string()
    } else if lower.contains("ec-3") || lower.contains("eac3") {
        "EAC3".to_string()
    } else if lower.contains("ac-3") || lower.contains("ac3") {
        "AC3".to_string()
    } else if lower == "unknown" || lower.is_empty() {
        "AUDIO".to_string()
    } else {
        raw.split('.').next().unwrap_or(raw).to_ascii_uppercase()
    }
}

fn extract_filesize(fmt: &Value) -> Option<u64> {
    fmt.get("filesize")
        .and_then(|v| v.as_u64())
        .or_else(|| fmt.get("filesize_approx").and_then(|v| v.as_u64()))
}

fn language_display_name(code: &str, entry_name: Option<&str>) -> String {
    if let Some(name) = entry_name {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let base = code.split('-').next().unwrap_or(code).to_ascii_lowercase();
    match base.as_str() {
        "en" => "English",
        "es" => "Spanish",
        "fr" => "French",
        "de" => "German",
        "it" => "Italian",
        "pt" => "Portuguese",
        "ja" => "Japanese",
        "ko" => "Korean",
        "zh" => "Chinese",
        "ru" => "Russian",
        "ar" => "Arabic",
        "hi" => "Hindi",
        "nl" => "Dutch",
        "sv" => "Swedish",
        "pl" => "Polish",
        "tr" => "Turkish",
        "vi" => "Vietnamese",
        "th" => "Thai",
        "id" => "Indonesian",
        "tl" | "fil" => "Filipino",
        _ => code,
    }
    .to_string()
}

/// Validates that a URL is an http/https link on an allowlisted media platform
/// (YouTube, Twitch, Facebook, Instagram), blocking option injection (`-` prefix),
/// non-HTTP schemes (`file://`, etc.), and SSRF to loopback/private/arbitrary hosts.
pub fn validate_media_url(raw_url: &str) -> Result<(&'static str, String), String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return Err("Please enter a valid YouTube, Twitch, Facebook, or Instagram URL.".to_string());
    }
    if trimmed.starts_with('-') || trimmed.chars().any(|c| c.is_control()) {
        return Err("Invalid URL format.".to_string());
    }

    let mut parsed = Url::parse(trimmed)
        .map_err(|_| "Invalid URL. Enter a full http(s) YouTube, Twitch, Facebook, or Instagram link.".to_string())?;
    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        return Err("Only http:// and https:// URLs are supported.".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("URLs containing embedded credentials are not allowed.".to_string());
    }
    if let Some(port) = parsed.port() {
        if port != 80 && port != 443 {
            return Err("Non-standard ports are not allowed.".to_string());
        }
    }

    let platform = detect_platform(trimmed).ok_or_else(|| {
        "Unsupported host. Clipperino supports YouTube, Twitch, Facebook, Instagram, TikTok, X, jav.guru, PornHub, XVideos, XHamster, SpankBang, and Eporner."
            .to_string()
    })?;

    reject_playlist_or_channel_url(&parsed, platform)?;

    // Always upgrade plaintext http:// to https:// so cookies/sessions are never exposed
    if parsed.scheme() == "http" {
        let _ = parsed.set_scheme("https");
        if parsed.port() == Some(80) {
            let _ = parsed.set_port(None);
        }
    }

    Ok((platform, parsed.to_string()))
}

/// Rejects pure playlist, channel, or live-stream homepage URLs so Clipperino strictly
/// operates on single VODs/clips (Q1, Q6).
fn reject_playlist_or_channel_url(parsed: &Url, platform: &str) -> Result<(), String> {
    let host = parsed
        .host_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let clean_host = host.strip_prefix("www.").unwrap_or(&host);
    let path = parsed.path().trim_end_matches('/');
    let lower_path = path.to_ascii_lowercase();

    match platform {
        "youtube" => {
            if clean_host == "youtu.be" {
                if path.is_empty() || path == "/" {
                    return Err("Enter a specific YouTube video URL.".to_string());
                }
                return Ok(());
            }
            if lower_path == "/playlist" || lower_path.starts_with("/playlist/") {
                return Err(
                    "Full playlist URLs are not supported. Paste a single video link instead."
                        .to_string(),
                );
            }
            if lower_path.is_empty()
                || lower_path.starts_with("/@")
                || lower_path.starts_with("/channel/")
                || lower_path == "/channel"
                || lower_path.starts_with("/c/")
                || lower_path.starts_with("/user/")
                || lower_path.starts_with("/feed")
                || lower_path == "/results"
                || lower_path.starts_with("/results/")
                || lower_path == "/hashtag"
                || lower_path.starts_with("/hashtag/")
                || lower_path == "/live"
            {
                return Err(
                    "Channel, search, and feed URLs are not supported. Paste a single video link instead."
                        .to_string(),
                );
            }
        }
        "twitch" => {
            if clean_host == "clips.twitch.tv" {
                if path.is_empty() || path == "/" {
                    return Err("Enter a specific Twitch clip URL.".to_string());
                }
                return Ok(());
            }
            let segments: Vec<&str> = lower_path
                .split('/')
                .filter(|s| !s.is_empty())
                .collect();
            let is_vod_or_clip = match segments.as_slice() {
                ["videos", id, ..] if !id.is_empty() => true,
                [_, "clip", slug, ..] if !slug.is_empty() => true,
                [_, "video", id, ..] if !id.is_empty() => true,
                _ => false,
            };
            if !is_vod_or_clip {
                return Err(
                    "Twitch live channels and homepages are not supported. Paste a VOD (/videos/...) or Clip URL."
                        .to_string(),
                );
            }
        }
        "facebook" => {
            if clean_host == "fb.watch" {
                if path.is_empty() || path == "/" {
                    return Err("Enter a specific Facebook video URL.".to_string());
                }
                return Ok(());
            }
            let is_video = lower_path.contains("/videos/")
                || lower_path.contains("/reel/")
                || lower_path.contains("/watch")
                || lower_path.contains("/share/v/")
                || lower_path.contains("/share/r/")
                || parsed.query_pairs().any(|(k, _)| k == "v");
            if !is_video {
                return Err(
                    "Facebook profiles and homepages are not supported. Paste a specific video or reel URL."
                        .to_string(),
                );
            }
        }
        "instagram" => {
            let is_media = lower_path.starts_with("/reel/")
                || lower_path.starts_with("/reels/")
                || lower_path.starts_with("/p/")
                || lower_path.starts_with("/tv/")
                || lower_path.starts_with("/stories/");
            if !is_media {
                return Err(
                    "Instagram profile pages are not supported. Paste a specific reel, post, or story URL."
                        .to_string(),
                );
            }
        }
        "tiktok" => {
            if clean_host == "vm.tiktok.com" || clean_host == "vt.tiktok.com" {
                if path.is_empty() || path == "/" {
                    return Err("Enter a specific TikTok video URL.".to_string());
                }
                return Ok(());
            }
            let segments: Vec<&str> = lower_path
                .split('/')
                .filter(|s| !s.is_empty())
                .collect();
            let is_video = match segments.as_slice() {
                [user, "video" | "photo", id, ..] if user.starts_with('@') && !id.is_empty() => true,
                ["t" | "v", id, ..] if !id.is_empty() => true,
                _ => false,
            };
            if !is_video {
                return Err(
                    "TikTok profiles, feeds, and tags are not supported. Paste a specific video URL."
                        .to_string(),
                );
            }
        }
        "x" => {
            let segments: Vec<&str> = lower_path
                .split('/')
                .filter(|s| !s.is_empty())
                .collect();
            let is_status = match segments.as_slice() {
                [user, "status" | "statuses", id, ..]
                    if !user.is_empty() && id.chars().all(|c| c.is_ascii_digit()) =>
                {
                    true
                }
                ["i", "web", "status", id, ..]
                    if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) =>
                {
                    true
                }
                _ => false,
            };
            if !is_status {
                return Err(
                    "X/Twitter profiles, timelines, and searches are not supported. Paste a specific post (/status/<id>) URL."
                        .to_string(),
                );
            }
        }
        "javguru" => {
            let has_search = parsed.query_pairs().any(|(k, _)| k == "s");
            let segments: Vec<&str> = lower_path
                .split('/')
                .filter(|s| !s.is_empty())
                .collect();
            let is_blocked_listing = has_search
                || segments.is_empty()
                || matches!(
                    segments[0],
                    "category"
                        | "tag"
                        | "actress"
                        | "studio"
                        | "maker"
                        | "series"
                        | "page"
                        | "search"
                        | "wp-admin"
                        | "wp-content"
                        | "most-watched-rank"
                );
            let is_video_page = !is_blocked_listing
                && segments.len() >= 1
                && segments[0].chars().all(|c| c.is_ascii_digit());
            if !is_video_page {
                return Err(
                    "jav.guru listings, categories, and search pages are not supported. Paste a specific video URL (e.g. jav.guru/<id>/<slug>/)."
                        .to_string(),
                );
            }
        }
        "pornhub" => {
            let is_video = (lower_path == "/view_video.php"
                && parsed.query_pairs().any(|(k, v)| k == "viewkey" && !v.is_empty()))
                || lower_path.starts_with("/embed/");
            if !is_video {
                return Err(
                    "PornHub channels, playlists, and search pages are not supported. Paste a single video URL."
                        .to_string(),
                );
            }
        }
        "xvideos" => {
            let is_video = lower_path.starts_with("/video.")
                || (lower_path.starts_with("/video")
                    && lower_path[6..].chars().next().is_some_and(|c| c.is_ascii_digit()))
                || lower_path.starts_with("/embedframe/");
            if !is_video {
                return Err(
                    "XVideos profiles, channels, and tags are not supported. Paste a single video URL."
                        .to_string(),
                );
            }
        }
        "xhamster" => {
            let is_video = lower_path.starts_with("/videos/") || lower_path.starts_with("/embed/");
            if !is_video {
                return Err(
                    "XHamster channels, categories, and searches are not supported. Paste a single video URL."
                        .to_string(),
                );
            }
        }
        "spankbang" => {
            let segments: Vec<&str> = lower_path
                .split('/')
                .filter(|s| !s.is_empty())
                .collect();
            let is_video = matches!(segments.as_slice(), [id, "video" | "embed", ..] if !id.is_empty());
            if !is_video {
                return Err(
                    "SpankBang playlists, profiles, and searches are not supported. Paste a single video URL."
                        .to_string(),
                );
            }
        }
        "eporner" => {
            let is_video = lower_path.starts_with("/video-")
                || lower_path.starts_with("/hd-porn/")
                || lower_path.starts_with("/embed/");
            if !is_video {
                return Err(
                    "Eporner categories and search pages are not supported. Paste a single video URL."
                        .to_string(),
                );
            }
        }
        "sulasok" => {
            let has_id = parsed
                .query_pairs()
                .any(|(k, v)| k.eq_ignore_ascii_case("id") && !v.trim().is_empty());
            let has_search = parsed
                .query_pairs()
                .any(|(k, _)| k.eq_ignore_ascii_case("search"))
                || (!has_id
                    && parsed
                        .query_pairs()
                        .any(|(k, _)| k.eq_ignore_ascii_case("s")));
            let is_listing = lower_path.is_empty()
                || lower_path == "/"
                || lower_path == "/search.php"
                || lower_path == "/categories.php"
                || lower_path == "/contact.php"
                || lower_path == "/dmca.php"
                || lower_path == "/2257.php"
                || lower_path == "/termsofservices.php"
                || lower_path.starts_with("/category/")
                || lower_path == "/category"
                || lower_path.starts_with("/tag/")
                || lower_path.starts_with("/tags/")
                || lower_path.starts_with("/actor/")
                || lower_path.starts_with("/actors/")
                || lower_path.starts_with("/search/")
                || lower_path == "/search"
                || lower_path.starts_with("/page/");
            if has_search || is_listing {
                return Err(
                    "Sulasok homepages, categories, tags, and search pages are not supported. Paste a single video URL."
                        .to_string(),
                );
            }
        }
        _ => {}
    }

    Ok(())
}

pub(crate) fn is_non_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || (v4.octets()[0] == 100 && (v4.octets()[1] & 0b1100_0000) == 64) // CGNAT 100.64.0.0/10
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (v6.segments()[0] & 0xfe00) == 0xfc00 // ULA fc00::/7
                || (v6.segments()[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
        }
    }
}

/// Validates that a remote thumbnail URL is HTTPS and does not target localhost/private IPs.
pub fn validate_thumbnail_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return None;
    }
    let parsed = Url::parse(trimmed).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    match parsed.host()? {
        Host::Domain(d) => {
            let lower = d.to_ascii_lowercase();
            if lower == "localhost"
                || lower.ends_with(".localhost")
                || lower.ends_with(".local")
                || lower.ends_with(".internal")
            {
                return None;
            }
        }
        Host::Ipv4(v4) => {
            if is_non_public_ip(IpAddr::V4(v4)) {
                return None;
            }
        }
        Host::Ipv6(v6) => {
            if is_non_public_ip(IpAddr::V6(v6)) {
                return None;
            }
        }
    }
    Some(parsed.to_string())
}

/// Builds the exact discrete argv array passed to `yt-dlp` for metadata analysis.
/// Always places `--` before the validated URL and never uses a shell string.
pub fn build_analyze_args(validated_url: &str, settings: &AppSettings) -> Vec<String> {
    build_analyze_args_full(validated_url, settings, has_node_runtime(), None)
}

#[cfg(test)]
pub(crate) fn build_analyze_args_with_node(
    validated_url: &str,
    settings: &AppSettings,
    node_available: bool,
) -> Vec<String> {
    build_analyze_args_full(validated_url, settings, node_available, None)
}

pub(crate) fn build_analyze_args_full(
    validated_url: &str,
    settings: &AppSettings,
    node_available: bool,
    referer: Option<&str>,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "--ignore-config".to_string(),
        "-4".to_string(),
        "--socket-timeout".to_string(),
        "15".to_string(),
    ];
    if node_available {
        args.push("--js-runtimes".to_string());
        args.push("node".to_string());
    }
    if let Some(ref_url) = referer {
        args.push("--referer".to_string());
        args.push(ref_url.to_string());
    }
    args.extend([
        "--dump-single-json".to_string(),
        "--no-playlist".to_string(),
        "--playlist-items".to_string(),
        "1".to_string(),
        "--no-warnings".to_string(),
        "--skip-download".to_string(),
    ]);
    let cookies = crate::settings::cookie_args(settings);
    if !cookies.is_empty() {
        args.push("--sleep-requests".to_string());
        args.push("1".to_string());
    }
    args.extend(cookies);
    args.push("--".to_string());
    args.push(validated_url.to_string());
    args
}

pub(crate) async fn read_stream_capped<R: AsyncRead + Unpin>(
    mut reader: R,
    max_bytes: usize,
) -> Result<(Vec<u8>, bool), std::io::Error> {
    let mut out = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        let n = reader.read(&mut chunk).await?;
        if n == 0 {
            return Ok((out, false));
        }
        if out.len().saturating_add(n) > max_bytes {
            return Ok((out, true));
        }
        out.extend_from_slice(&chunk[..n]);
    }
}

pub async fn analyze_media_url(
    app: &AppHandle,
    url: &str,
    settings: &AppSettings,
    active_pid_slot: Arc<Mutex<Option<u32>>>,
) -> Result<MediaAnalysis, String> {
    let (platform_str, validated_url) = validate_media_url(url)?;

    // Terminate any previous hung analysis process before starting a new one
    if let Some(prev_pid) = active_pid_slot.lock().await.take() {
        kill_process_tree(prev_pid).await;
    }

    let platform = platform_str.to_string();

    // For jav.guru (no native yt-dlp extractor), resolve all embedded streaming service tabs
    // (Stream VO, Stream LU, Stream SB, etc.) and try each candidate in priority order until yt-dlp succeeds.
    let (targets, fallback_title, fallback_thumb): (
        Vec<(String, Option<String>)>,
        Option<String>,
        Option<String>,
    ) = if platform_str == "javguru" {
        let res = crate::javguru::resolve_javguru_embed(&validated_url).await?;
        let pairs = res
            .candidates
            .into_iter()
            .take(5)
            .map(|c| (c.embed_url, Some(c.referer)))
            .collect();
        (pairs, res.page_title, res.page_thumbnail)
    } else if platform_str == "sulasok" {
        let res = crate::javguru::resolve_sulasok_embed(&validated_url).await?;
        let pairs = res
            .candidates
            .into_iter()
            .take(5)
            .map(|c| (c.embed_url, Some(c.referer)))
            .collect();
        (pairs, res.page_title, res.page_thumbnail)
    } else {
        (vec![(validated_url.clone(), None)], None, None)
    };

    let yt_dlp = resolve_sidecar_path(app, "yt-dlp")
        .ok_or_else(|| "yt-dlp sidecar binary not found. Verify src-tauri/binaries.".to_string())?;

    let mut last_err = String::from("Analysis failed.");

    for (target_url, resolved_referer) in targets {
        match run_yt_dlp_analyze_once(
            &yt_dlp,
            &target_url,
            resolved_referer.as_deref(),
            &platform,
            settings,
            &active_pid_slot,
        )
        .await
        {
            Ok(mut analysis) => {
                if let Some(ref_url) = resolved_referer {
                    analysis.referer = Some(ref_url);
                    analysis.webpage_url = target_url;
                    if let Some(ref t) = fallback_title {
                        let lower = analysis.title.to_ascii_lowercase();
                        if analysis.title == "Untitled Media"
                            || lower == "embed"
                            || lower == "index"
                            || lower == "master"
                            || lower == "playlist"
                            || lower.len() < 4
                        {
                            analysis.title = t.clone();
                        }
                    }
                    if analysis.thumbnail.is_none() {
                        analysis.thumbnail = fallback_thumb.clone();
                    }
                }
                return Ok(analysis);
            }
            Err(err) => {
                last_err = err;
            }
        }
    }

    Err(last_err)
}

async fn run_yt_dlp_analyze_once(
    yt_dlp: &std::path::Path,
    target_url: &str,
    resolved_referer: Option<&str>,
    platform: &str,
    settings: &AppSettings,
    active_pid_slot: &Arc<Mutex<Option<u32>>>,
) -> Result<MediaAnalysis, String> {
    let mut cmd = hidden_command(yt_dlp);
    cmd.args(build_analyze_args_full(
        target_url,
        settings,
        has_node_runtime(),
        resolved_referer,
    ));
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn yt-dlp: {e}"))?;

    let pid = child.id();
    {
        let mut slot = active_pid_slot.lock().await;
        *slot = pid;
    }

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let run_bounded = async {
        let stdout_fut = async {
            match stdout_pipe {
                Some(pipe) => {
                    let res = read_stream_capped(pipe, MAX_ANALYZE_STDOUT_BYTES).await;
                    if let Ok((_, true)) = &res {
                        if let Some(p) = pid {
                            kill_process_tree(p).await;
                        }
                    }
                    res
                }
                None => Ok((Vec::new(), false)),
            }
        };
        let stderr_fut = async {
            match stderr_pipe {
                Some(pipe) => read_stream_capped(pipe, MAX_ANALYZE_STDERR_BYTES).await,
                None => Ok((Vec::new(), false)),
            }
        };
        let (status_res, stdout_res, stderr_res) =
            tokio::join!(child.wait(), stdout_fut, stderr_fut);
        (status_res, stdout_res, stderr_res)
    };

    let (status, stdout_bytes, stdout_capped, stderr_bytes) =
        match tokio::time::timeout(Duration::from_secs(45), run_bounded).await {
            Ok((status_res, stdout_res, stderr_res)) => {
                let mut slot = active_pid_slot.lock().await;
                if *slot == pid {
                    *slot = None;
                }
                let status =
                    status_res.map_err(|e| format!("Failed waiting for yt-dlp: {e}"))?;
                let (stdout_bytes, stdout_capped) =
                    stdout_res.map_err(|e| format!("Failed reading yt-dlp stdout: {e}"))?;
                let (stderr_bytes, _) = stderr_res.unwrap_or((Vec::new(), false));
                (status, stdout_bytes, stdout_capped, stderr_bytes)
            }
            Err(_) => {
                if let Some(p) = pid {
                    kill_process_tree(p).await;
                }
                let mut slot = active_pid_slot.lock().await;
                if *slot == pid {
                    *slot = None;
                }
                return Err(
                    "Analysis timed out after 45s. Check network access or enable Cookies in Settings."
                        .to_string(),
                );
            }
        };

    if stdout_capped {
        return Err(
            "Metadata payload exceeded the 16 MB safety limit (likely a large playlist or channel). Paste a single video URL."
                .to_string(),
        );
    }

    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr_bytes).trim().to_string();
        let hint = if stderr.contains("HTTP Error 429") || stderr.contains("Too Many Requests") {
            "\nTip: Rate-limited (HTTP 429). Wait a few minutes, keep Safe Host Pacing ON, or reduce concurrency in Settings."
        } else if stderr.contains("Sign in")
            || stderr.contains("cookies")
            || stderr.contains("login")
            || stderr.contains("HTTP Error 403")
        {
            "\nTip: Enable browser cookies (Firefox recommended) or a cookies.txt file in Settings."
        } else {
            ""
        };
        return Err(format!(
            "Analysis failed: {}{}",
            if stderr.is_empty() {
                "yt-dlp returned a non-zero exit code."
            } else {
                &stderr
            },
            hint
        ));
    }

    let stdout = String::from_utf8_lossy(&stdout_bytes);
    let json: Value = serde_json::from_str(&stdout)
        .map_err(|e| format!("Failed to parse yt-dlp metadata JSON: {e}"))?;

    parse_media_json(&json, target_url, platform)
}

/// Parses yt-dlp metadata JSON into Clipperino's 3-column lossless format matrix,
/// rejecting active livestreams / upcoming premieres and filtering unsafe IDs.
pub fn parse_media_json(
    json: &Value,
    validated_url: &str,
    platform: &str,
) -> Result<MediaAnalysis, String> {
    // If playlist/entry wrapper returned, unwrap first entry cleanly
    let root = if json.get("formats").is_none() {
        json.get("entries")
            .and_then(|e| e.as_array())
            .and_then(|arr| arr.first())
            .unwrap_or(json)
    } else {
        json
    };

    // Reject active livestreams and scheduled premieres; allow finished VODs (was_live / post_live)
    let is_live = root
        .get("is_live")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let is_upcoming = root
        .get("is_upcoming")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let live_status = root
        .get("live_status")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if is_live || live_status == "is_live" {
        return Err(
            "Active livestreams are not supported. Wait until the stream finishes to download the VOD."
                .to_string(),
        );
    }
    if is_upcoming || live_status == "is_upcoming" {
        return Err(
            "Upcoming premieres have no downloadable media yet. Try again after the broadcast starts or finishes."
                .to_string(),
        );
    }

    let title = root
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Untitled Media")
        .to_string();
    let uploader = root
        .get("uploader")
        .or_else(|| root.get("channel"))
        .or_else(|| root.get("creator"))
        .and_then(|v| v.as_str())
        .unwrap_or("Unknown Creator")
        .to_string();
    let webpage_url = root
        .get("webpage_url")
        .and_then(|v| v.as_str())
        .and_then(|wp| validate_media_url(wp).ok().map(|(_, clean)| clean))
        .unwrap_or_else(|| validated_url.to_string());
    let duration_sec = root.get("duration").and_then(|v| v.as_f64());
    let thumbnail = root
        .get("thumbnail")
        .and_then(|v| v.as_str())
        .and_then(validate_thumbnail_url);
    let upload_date = root
        .get("upload_date")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let view_count = root.get("view_count").and_then(|v| v.as_u64());

    let formats_arr = root
        .get("formats")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    // 1) Parse raw Audio-Only formats first so DASH video streams can pair with compatible native audio
    let mut raw_audio: Vec<AudioFormatOption> = Vec::new();
    for fmt in &formats_arr {
        let format_id = match fmt.get("format_id").and_then(|v| v.as_str()) {
            Some(id) if validate_format_id(id).is_ok() => id.trim().to_string(),
            _ => continue,
        };
        let ext = fmt
            .get("ext")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext.is_empty() || ext == "mhtml" {
            continue;
        }

        let vcodec = fmt.get("vcodec").and_then(|v| v.as_str()).unwrap_or("none");
        let acodec = fmt.get("acodec").and_then(|v| v.as_str()).unwrap_or("none");

        if vcodec != "none" || acodec == "none" {
            continue;
        }

        let abr = fmt
            .get("abr")
            .and_then(|v| v.as_f64())
            .or_else(|| fmt.get("tbr").and_then(|v| v.as_f64()));
        let asr = fmt.get("asr").and_then(|v| v.as_u64()).map(|v| v as u32);
        let filesize = extract_filesize(fmt);
        let language = fmt
            .get("language")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let acodec_norm = normalize_acodec(acodec);

        let abr_label = abr
            .map(|b| format!("{}k", b.round() as u32))
            .unwrap_or_else(|| "RAW".to_string());
        let label = format!("{abr_label} {acodec_norm}");

        raw_audio.push(AudioFormatOption {
            id: format!("aud:{format_id}"),
            format_id,
            ext,
            acodec: acodec_norm,
            abr_kbps: abr,
            asr_hz: asr,
            filesize_bytes: filesize,
            language,
            label,
        });
    }

    // Sort audio descending by bitrate, preferring native m4a/webm
    raw_audio.sort_by(|a, b| {
        let b_abr = b.abr_kbps.unwrap_or(0.0);
        let a_abr = a.abr_kbps.unwrap_or(0.0);
        b_abr
            .partial_cmp(&a_abr)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.filesize_bytes.cmp(&a.filesize_bytes))
    });

    // Identify best native audio tracks for lossless DASH pairing (-c copy)
    let best_m4a = raw_audio
        .iter()
        .find(|a| a.ext == "m4a" || a.acodec == "AAC")
        .cloned();
    let best_webm_audio = raw_audio
        .iter()
        .find(|a| a.ext == "webm" || a.acodec == "OPUS")
        .cloned();
    let best_any_audio = raw_audio.first().cloned();

    // Deduplicate audio column nicely by (ext, acodec, rounded_abr, language)
    let mut audio_seen: HashSet<(String, String, u32, Option<String>)> = HashSet::new();
    let mut audio_formats: Vec<AudioFormatOption> = Vec::new();
    for aud in raw_audio {
        let abr_bucket = aud.abr_kbps.map(|b| (b / 4.0).round() as u32 * 4).unwrap_or(0);
        let key = (
            aud.ext.clone(),
            aud.acodec.clone(),
            abr_bucket,
            aud.language.clone(),
        );
        if audio_seen.insert(key) {
            audio_formats.push(aud);
        }
    }

    // 2) Parse Video formats (Progressive direct + DASH lossless stream-copy remux)
    let mut raw_videos: Vec<VideoFormatOption> = Vec::new();
    for fmt in &formats_arr {
        let format_id = match fmt.get("format_id").and_then(|v| v.as_str()) {
            Some(id) if validate_format_id(id).is_ok() => id.trim().to_string(),
            _ => continue,
        };
        let ext = fmt
            .get("ext")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext.is_empty() || ext == "mhtml" || ext == "jpg" || ext == "webp" || ext == "png" {
            continue;
        }

        let vcodec_raw = fmt.get("vcodec").and_then(|v| v.as_str());
        let acodec_raw = fmt.get("acodec").and_then(|v| v.as_str());
        let format_note = fmt
            .get("format_note")
            .and_then(|v| v.as_str())
            .unwrap_or("");

        if format_note.to_ascii_lowercase().contains("storyboard") {
            continue;
        }
        if matches!(vcodec_raw, Some("none") | Some("images")) {
            continue;
        }

        let height = fmt.get("height").and_then(|v| v.as_u64()).map(|v| v as u32);
        let width = fmt.get("width").and_then(|v| v.as_u64()).map(|v| v as u32);

        // Require either a known video codec or valid pixel dimensions
        if vcodec_raw.is_none() && height.is_none() {
            continue;
        }

        let fps = fmt.get("fps").and_then(|v| v.as_f64());
        let tbr = fmt
            .get("tbr")
            .and_then(|v| v.as_f64())
            .or_else(|| fmt.get("vbr").and_then(|v| v.as_f64()));
        let video_size = extract_filesize(fmt);
        let vcodec_norm = normalize_vcodec(vcodec_raw.unwrap_or("unknown"));

        // Determine Progressive vs DASH video-only
        let is_video_only = matches!(acodec_raw, Some("none"));

        let (is_progressive, paired_audio_id, acodec_norm, target_ext, total_size) =
            if !is_video_only {
                (
                    true,
                    None,
                    acodec_raw.map(normalize_acodec),
                    ext.clone(),
                    video_size,
                )
            } else {
                // Pair DASH video stream with compatible native audio for strict ffmpeg -c copy remux
                let paired = if ext == "mp4" {
                    best_m4a.as_ref().or(best_any_audio.as_ref())
                } else if ext == "webm" {
                    best_webm_audio.as_ref().or(best_any_audio.as_ref())
                } else {
                    best_any_audio.as_ref()
                };

                if let Some(aud) = paired {
                    let container = if ext == "mp4" && (aud.ext == "m4a" || aud.acodec == "AAC") {
                        "mp4".to_string()
                    } else if ext == "webm" && (aud.ext == "webm" || aud.acodec == "OPUS") {
                        "webm".to_string()
                    } else {
                        "mkv".to_string()
                    };
                    let combined_size = match (video_size, aud.filesize_bytes) {
                        (Some(v), Some(a)) => Some(v + a),
                        (Some(v), None) => Some(v),
                        _ => None,
                    };
                    (
                        false,
                        Some(aud.format_id.clone()),
                        Some(aud.acodec.clone()),
                        container,
                        combined_size,
                    )
                } else {
                    // Silent clip with no audio tracks at all
                    (true, None, None, ext.clone(), video_size)
                }
            };

        let res_str = match height {
            Some(h) if h >= 2160 => format!("{h}p 4K"),
            Some(h) if h >= 1440 => format!("{h}p QHD"),
            Some(h) => format!("{h}p"),
            None => fmt
                .get("resolution")
                .and_then(|v| v.as_str())
                .unwrap_or("VIDEO")
                .to_string(),
        };

        let fps_suffix = match fps {
            Some(f) if f >= 48.0 => format!(" {}", f.round() as u32),
            _ => String::new(),
        };

        let short_res = match height {
            Some(h) => {
                if let Some(f) = fps {
                    if f >= 48.0 {
                        format!("{h}p{}", f.round() as u32)
                    } else {
                        format!("{h}p")
                    }
                } else {
                    format!("{h}p")
                }
            }
            None => res_str.clone(),
        };

        let note = if is_progressive {
            "DIRECT".to_string()
        } else {
            "REMUX -c copy".to_string()
        };

        let label = format!(
            "{short_res} {} {}",
            target_ext.to_ascii_uppercase(),
            vcodec_norm
        );

        raw_videos.push(VideoFormatOption {
            id: format!("vid:{format_id}"),
            format_id,
            paired_audio_id,
            resolution: format!("{res_str}{fps_suffix}"),
            width,
            height,
            fps,
            ext: target_ext,
            vcodec: vcodec_norm,
            acodec: acodec_norm,
            is_progressive,
            filesize_bytes: total_size,
            tbr_kbps: tbr,
            note,
            label,
        });
    }

    // Sort videos descending by height, then fps, then bitrate
    raw_videos.sort_by(|a, b| {
        b.height
            .unwrap_or(0)
            .cmp(&a.height.unwrap_or(0))
            .then_with(|| {
                b.fps
                    .unwrap_or(0.0)
                    .partial_cmp(&a.fps.unwrap_or(0.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| b.is_progressive.cmp(&a.is_progressive))
            .then_with(|| {
                b.tbr_kbps
                    .unwrap_or(0.0)
                    .partial_cmp(&a.tbr_kbps.unwrap_or(0.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    // Deduplicate identical (height, fps_bucket, ext, vcodec, is_progressive) keeping highest bitrate
    let mut video_seen: HashSet<(Option<u32>, u32, String, String, bool)> = HashSet::new();
    let mut video_formats: Vec<VideoFormatOption> = Vec::new();
    for vid in raw_videos {
        let fps_bucket = vid.fps.map(|f| if f >= 48.0 { 60 } else { 30 }).unwrap_or(0);
        let key = (
            vid.height,
            fps_bucket,
            vid.ext.clone(),
            vid.vcodec.clone(),
            vid.is_progressive,
        );
        if video_seen.insert(key) {
            video_formats.push(vid);
        }
    }

    // 3) Parse raw Subtitles (.vtt / .srt) from both manual subtitles and automatic_captions
    let mut subtitle_tracks: Vec<SubtitleOption> = Vec::new();
    let mut collect_subs = |field: &str, is_auto: bool| {
        if let Some(map) = root.get(field).and_then(|v| v.as_object()) {
            for (lang_code, tracks_val) in map {
                if lang_code == "live_chat" || validate_sub_lang(lang_code).is_err() {
                    continue;
                }
                let Some(tracks) = tracks_val.as_array() else {
                    continue;
                };
                let mut found_exts: HashMap<String, Option<String>> = HashMap::new();
                for t in tracks {
                    let ext = t
                        .get("ext")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if ext == "vtt" || ext == "srt" {
                        let name = t.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
                        found_exts.entry(ext).or_insert(name);
                    }
                }
                // Prefer raw vtt & srt; if neither was explicitly listed, skip non-raw binary/json formats
                for ext in ["vtt", "srt"] {
                    if let Some(name_opt) = found_exts.get(ext) {
                        let lang_name = language_display_name(lang_code, name_opt.as_deref());
                        let tag = if is_auto { "AUTO" } else { "MANUAL" };
                        subtitle_tracks.push(SubtitleOption {
                            id: format!("sub:{tag}:{lang_code}:{ext}"),
                            lang_code: lang_code.clone(),
                            lang_name: lang_name.clone(),
                            ext: ext.to_string(),
                            is_auto,
                            label: format!(
                                "{} {} .{}",
                                lang_code.to_ascii_uppercase(),
                                tag,
                                ext.to_ascii_uppercase()
                            ),
                        });
                    }
                }
            }
        }
    };

    collect_subs("subtitles", false);
    collect_subs("automatic_captions", true);

    // Sort subtitles: manual first, English prioritized, then alphabetical
    subtitle_tracks.sort_by(|a, b| {
        let a_en = a.lang_code == "en" || a.lang_code.starts_with("en-");
        let b_en = b.lang_code == "en" || b.lang_code.starts_with("en-");
        a.is_auto
            .cmp(&b.is_auto)
            .then_with(|| b_en.cmp(&a_en))
            .then_with(|| a.lang_name.cmp(&b.lang_name))
            .then_with(|| a.ext.cmp(&b.ext))
    });

    Ok(MediaAnalysis {
        url: validated_url.to_string(),
        webpage_url,
        referer: None,
        platform: platform.to_string(),
        title,
        uploader,
        duration_sec,
        thumbnail,
        upload_date,
        view_count,
        video_formats,
        audio_formats,
        subtitle_tracks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_supported_platforms() {
        assert_eq!(
            detect_platform("https://www.youtube.com/watch?v=jNQXAC9IVRw"),
            Some("youtube")
        );
        assert_eq!(detect_platform("https://youtu.be/jNQXAC9IVRw"), Some("youtube"));
        assert_eq!(
            detect_platform("https://www.twitch.tv/videos/123456789"),
            Some("twitch")
        );
        assert_eq!(
            detect_platform("https://clips.twitch.tv/SomeClipSlug"),
            Some("twitch")
        );
        assert_eq!(
            detect_platform("https://www.facebook.com/watch/?v=12345"),
            Some("facebook")
        );
        assert_eq!(
            detect_platform("https://www.instagram.com/reel/ABC123/"),
            Some("instagram")
        );
        assert_eq!(detect_platform("https://example.com/video"), None);
    }

    #[test]
    fn rejects_ssrf_non_http_and_option_injection_urls() {
        // Option injection attempts
        assert!(validate_media_url("--config-locations=evil.conf").is_err());
        assert!(validate_media_url("-f best https://youtube.com/watch?v=1").is_err());
        // Non-HTTP schemes
        assert!(validate_media_url("file:///C:/Windows/win.ini").is_err());
        assert!(validate_media_url("ftp://youtube.com/file").is_err());
        // SSRF / loopback / RFC1918 / cloud metadata / non-allowlisted hosts
        assert!(validate_media_url("http://127.0.0.1:8080/admin").is_err());
        assert!(validate_media_url("http://169.254.169.254/latest/meta-data/").is_err());
        assert!(validate_media_url("http://192.168.1.1/").is_err());
        assert!(validate_media_url("https://evil.example/watch?v=1").is_err());
        assert!(validate_media_url("https://user:pass@www.youtube.com/watch?v=1").is_err());
        // Valid allowlisted URLs
        assert!(validate_media_url("https://www.youtube.com/watch?v=jNQXAC9IVRw").is_ok());
        assert!(validate_media_url("https://www.twitch.tv/videos/12345").is_ok());
    }

    #[test]
    fn validates_thumbnail_urls() {
        assert!(validate_thumbnail_url("https://i.ytimg.com/vi/abc/hqdefault.jpg").is_some());
        assert!(validate_thumbnail_url("http://i.ytimg.com/vi/abc/hqdefault.jpg").is_none());
        assert!(validate_thumbnail_url("https://127.0.0.1/img.png").is_none());
        assert!(validate_thumbnail_url("https://localhost/img.png").is_none());
        assert!(validate_thumbnail_url("https://169.254.169.254/latest").is_none());
        assert!(validate_thumbnail_url("file:///C:/Windows/win.ini").is_none());
    }

    #[test]
    fn rejects_pure_playlist_and_channel_urls() {
        let rejected = [
            "https://www.youtube.com/playlist?list=PL123456",
            "https://www.youtube.com/@SomeCreator",
            "https://www.youtube.com/@SomeCreator/videos",
            "https://www.youtube.com/channel/UC1234567890",
            "https://www.youtube.com/c/SomeChannel",
            "https://www.youtube.com/",
            "https://www.twitch.tv/shroud",
            "https://www.twitch.tv/",
        ];
        for url in rejected {
            assert!(
                validate_media_url(url).is_err(),
                "Playlist/channel URL should be rejected: {url}"
            );
        }

        let allowed = [
            "https://www.youtube.com/watch?v=jNQXAC9IVRw&list=PL123456",
            "https://www.twitch.tv/videos/123456789",
            "https://www.twitch.tv/shroud/clip/CoolClipSlug",
            "https://clips.twitch.tv/CoolClipSlug",
        ];
        for url in allowed {
            assert!(
                validate_media_url(url).is_ok(),
                "Single VOD/clip URL should be allowed: {url}"
            );
        }
    }

    #[test]
    fn parses_progressive_dash_audio_subtitles_and_filters_unsafe_ids() {
        let sample = serde_json::json!({
            "title": "Test 4K Clip",
            "uploader": "Clipperino Labs",
            "webpage_url": "https://www.youtube.com/watch?v=jNQXAC9IVRw",
            "duration": 120.0,
            "thumbnail": "https://i.ytimg.com/vi/jNQXAC9IVRw/maxresdefault.jpg",
            "live_status": "was_live",
            "formats": [
                {
                    "format_id": "140",
                    "ext": "m4a",
                    "vcodec": "none",
                    "acodec": "mp4a.40.2",
                    "abr": 128.0,
                    "filesize": 2000000
                },
                {
                    "format_id": "251",
                    "ext": "webm",
                    "vcodec": "none",
                    "acodec": "opus",
                    "abr": 160.0,
                    "filesize": 2500000
                },
                {
                    "format_id": "137",
                    "ext": "mp4",
                    "vcodec": "avc1.640028",
                    "acodec": "none",
                    "height": 1080,
                    "fps": 60.0,
                    "tbr": 4500.0,
                    "filesize": 50000000
                },
                {
                    "format_id": "248",
                    "ext": "webm",
                    "vcodec": "vp9",
                    "acodec": "none",
                    "height": 1080,
                    "fps": 30.0,
                    "tbr": 3200.0,
                    "filesize": 40000000
                },
                {
                    "format_id": "18",
                    "ext": "mp4",
                    "vcodec": "avc1.42001E",
                    "acodec": "mp4a.40.2",
                    "height": 360,
                    "fps": 30.0,
                    "tbr": 600.0,
                    "filesize": 8000000
                },
                {
                    "format_id": "--exec=calc",
                    "ext": "mp4",
                    "vcodec": "avc1",
                    "acodec": "none",
                    "height": 2160
                }
            ],
            "subtitles": {
                "es": [{ "ext": "vtt", "name": "Spanish" }],
                "en": [{ "ext": "vtt", "name": "English" }, { "ext": "srt", "name": "English" }],
                "../evil": [{ "ext": "vtt" }]
            },
            "automatic_captions": {
                "en": [{ "ext": "vtt", "name": "English" }]
            }
        });

        let analysis =
            parse_media_json(&sample, "https://www.youtube.com/watch?v=jNQXAC9IVRw", "youtube")
                .expect("finished was_live VOD should parse cleanly");

        // Unsafe format_id filtered out
        assert!(analysis.video_formats.iter().all(|v| v.format_id != "--exec=calc"));
        // DASH mp4 pairs with m4a (140) -> .mp4
        let v137 = analysis.video_formats.iter().find(|v| v.format_id == "137").unwrap();
        assert!(!v137.is_progressive);
        assert_eq!(v137.paired_audio_id.as_deref(), Some("140"));
        assert_eq!(v137.ext, "mp4");
        assert_eq!(v137.filesize_bytes, Some(52_000_000));
        // DASH webm pairs with webm opus (251) -> .webm
        let v248 = analysis.video_formats.iter().find(|v| v.format_id == "248").unwrap();
        assert_eq!(v248.paired_audio_id.as_deref(), Some("251"));
        assert_eq!(v248.ext, "webm");
        // Progressive stays direct
        let v18 = analysis.video_formats.iter().find(|v| v.format_id == "18").unwrap();
        assert!(v18.is_progressive);
        assert!(v18.paired_audio_id.is_none());
        // Subtitles: manual English prioritized first, invalid lang filtered out
        assert!(analysis.subtitle_tracks.iter().all(|s| s.lang_code != "../evil"));
        assert_eq!(analysis.subtitle_tracks[0].lang_code, "en");
        assert!(!analysis.subtitle_tracks[0].is_auto);
    }

    #[test]
    fn rejects_active_livestreams_and_upcoming_premieres() {
        let live_json = serde_json::json!({
            "title": "Live Stream",
            "is_live": true,
            "live_status": "is_live",
            "formats": []
        });
        assert!(parse_media_json(&live_json, "https://www.youtube.com/watch?v=1", "youtube").is_err());

        let upcoming_json = serde_json::json!({
            "title": "Premiere Tomorrow",
            "is_upcoming": true,
            "live_status": "is_upcoming",
            "formats": []
        });
        assert!(
            parse_media_json(&upcoming_json, "https://www.youtube.com/watch?v=1", "youtube")
                .is_err()
        );

        let post_live_json = serde_json::json!({
            "title": "Finished Stream VOD",
            "is_live": false,
            "live_status": "post_live",
            "formats": []
        });
        assert!(
            parse_media_json(&post_live_json, "https://www.youtube.com/watch?v=1", "youtube")
                .is_ok()
        );
    }

    #[test]
    fn build_analyze_args_adds_playlist_guard_and_cookie_sleep() {
        use crate::models::CookieMode;
        let url = "https://www.youtube.com/watch?v=jNQXAC9IVRw";
        let mut settings = AppSettings::default();
        let args_no_cookie = build_analyze_args_with_node(url, &settings, false);
        assert!(args_no_cookie.windows(2).any(|w| w == ["--playlist-items", "1"]));
        assert!(!args_no_cookie.iter().any(|a| a == "--sleep-requests"));
        assert!(!args_no_cookie.iter().any(|a| a == "--js-runtimes"));

        // CookieMode::File with empty or nonexistent file must NOT pass --sleep-requests 1
        settings.cookie_mode = CookieMode::File;
        settings.cookie_file_path = "C:\\nonexistent\\cookies.txt".to_string();
        let args_missing_cookie = build_analyze_args_with_node(url, &settings, true);
        assert!(!args_missing_cookie.iter().any(|a| a == "--sleep-requests"));
        assert!(args_missing_cookie.windows(2).any(|w| w == ["--js-runtimes", "node"]));

        // Browser cookies actually pass cookie args -> --sleep-requests 1 enabled
        settings.cookie_mode = CookieMode::Browser;
        let args_cookie = build_analyze_args_with_node(url, &settings, true);
        assert!(args_cookie.windows(2).any(|w| w == ["--sleep-requests", "1"]));
    }
}
