use std::path::Path;
use uuid::Uuid;

use crate::analyzer::{
    build_analyze_args, detect_platform, validate_media_url, validate_thumbnail_url,
};
use crate::downloader::{
    allocate_unique_path, build_download_args, ensure_contained_dest, sanitize_filename,
    sanitize_media_extension, validate_download_item_url, validate_format_id, validate_sub_lang,
    ConcurrencyLimiter, DownloadManager,
};
use crate::models::{AppSettings, CookieBrowser, CookieMode, DownloadSelectionItem};
use crate::settings::{cookie_args, sanitize_hex_color, sanitize_speed_limit};
use crate::sidecar::{
    hidden_command, parse_sha256sums, resolve_system32_binary, sha256_file_hex,
};

fn sample_video_item(url: &str) -> DownloadSelectionItem {
    DownloadSelectionItem {
        kind: "video".to_string(),
        url: url.to_string(),
        title: "Sample Clip".to_string(),
        platform: "youtube".to_string(),
        format_id: "137".to_string(),
        paired_audio_id: Some("140".to_string()),
        is_progressive: false,
        target_ext: "mp4".to_string(),
        sub_lang: None,
        sub_is_auto: false,
        label: "1080p MP4 H.264".to_string(),
        estimated_bytes: Some(1024),
        referer: None,
    }
}

// ============================================================================
// 1. SSRF & Scheme / Domain Allowlist Tests
// ============================================================================

#[test]
fn blocks_ssrf_loopback_metadata_private_ips_and_local_schemes() {
    let ssrf_payloads = [
        // Loopback & localhost
        "http://127.0.0.1",
        "http://127.0.0.1:8080/admin",
        "https://127.0.0.1/watch?v=1",
        "http://localhost",
        "http://localhost:1420/",
        "http://[::1]/",
        "http://0.0.0.0/",
        // AWS / GCP / Azure cloud metadata
        "http://169.254.169.254",
        "http://169.254.169.254/latest/meta-data/iam/security-credentials/",
        "http://169.254.169.254/computeMetadata/v1/",
        // RFC1918 & CGNAT private ranges
        "http://10.0.0.1/internal",
        "http://172.16.0.1/status",
        "http://192.168.1.1/router",
        "http://100.64.0.1/",
        // Local file & non-HTTP schemes
        "file:///etc/passwd",
        "file:///C:/Windows/System32/drivers/etc/hosts",
        "file://localhost/etc/passwd",
        "ftp://www.youtube.com/watch?v=1",
        "gopher://127.0.0.1:6379/_INFO",
        "javascript:alert(1)",
        "data:text/html,<script>alert(1)</script>",
        "ytsearch:test",
        // Authority / userinfo SSRF spoofing
        "https://www.youtube.com@127.0.0.1/watch?v=1",
        "https://youtube.com@169.254.169.254/latest/meta-data/",
        "https://user:pass@www.youtube.com/watch?v=1",
        // Domain suffix / prefix spoofing
        "https://youtube.com.evil.com/watch?v=1",
        "https://notyoutube.com/watch?v=1",
        "https://evilfacebook.com/watch/?v=1",
        "https://instagram.com.attacker.tld/reel/ABC/",
        "https://twitch.tv.attacker.tld/videos/123",
    ];

    for payload in ssrf_payloads {
        assert!(
            validate_media_url(payload).is_err(),
            "SSRF payload should have been rejected: {payload}"
        );
    }
}

#[test]
fn blocks_ssrf_and_insecure_thumbnail_urls() {
    let bad_thumbs = [
        "http://127.0.0.1/thumb.jpg",
        "https://127.0.0.1/thumb.jpg",
        "https://169.254.169.254/latest/meta-data/",
        "https://10.0.0.10/img.png",
        "https://172.16.5.4/img.png",
        "https://192.168.0.1/img.png",
        "https://localhost/img.png",
        "https://sub.localhost/img.png",
        "https://printer.local/img.png",
        "https://service.internal/img.png",
        "https://[::1]/img.png",
        "https://[fc00::1]/img.png",
        "https://[fe80::1]/img.png",
        "http://i.ytimg.com/vi/abc/hqdefault.jpg",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "https://i.ytimg.com/vi/abc\r\nX-Injected: 1",
    ];

    for thumb in bad_thumbs {
        assert!(
            validate_thumbnail_url(thumb).is_none(),
            "Thumbnail URL should have been rejected: {thumb}"
        );
    }

    assert!(validate_thumbnail_url("https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg").is_some());
    assert!(validate_thumbnail_url("https://static-cdn.jtvnw.net/cf_vods/thumb.jpg").is_some());
}

#[test]
fn rejects_invalid_and_unsupported_domains_while_allowing_supported_platforms() {
    let unsupported = [
        "",
        "   ",
        "not-a-url",
        "youtube.com/watch?v=jNQXAC9IVRw",
        "ht!tp://www.youtube.com/watch?v=1",
        "https://example.com/video.mp4",
        "https://vimeo.com/123456789",
        "https://dailymotion.com/video/x8abc",
        "https://tiktok.com.evil.com/@user/video/123",
        "https://x.com.evil.com/user/status/123",
        "https://jav.guru.evil.com/12345/sample/",
        "https://pornhub.com.evil.com/view_video.php?viewkey=ph123",
    ];

    for u in unsupported {
        assert!(
            validate_media_url(u).is_err(),
            "Unsupported/invalid URL should fail: {u}"
        );
    }

    let valid = [
        ("https://www.youtube.com/watch?v=jNQXAC9IVRw", "youtube"),
        ("https://youtu.be/jNQXAC9IVRw", "youtube"),
        ("https://m.youtube.com/shorts/abcdef12345", "youtube"),
        ("https://music.youtube.com/watch?v=jNQXAC9IVRw", "youtube"),
        ("https://www.twitch.tv/videos/123456789", "twitch"),
        ("https://clips.twitch.tv/FunnyClipSlug", "twitch"),
        ("https://m.twitch.tv/videos/123456789", "twitch"),
        ("https://www.facebook.com/watch/?v=123456", "facebook"),
        ("https://fb.watch/abc123/", "facebook"),
        ("https://www.instagram.com/reel/ABC123/", "instagram"),
        ("https://instagr.am/p/XYZ789/", "instagram"),
        ("https://www.tiktok.com/@user/video/7123456789012345678", "tiktok"),
        ("https://vm.tiktok.com/ZM8abc123/", "tiktok"),
        ("https://x.com/user/status/1234567890123456789", "x"),
        ("https://twitter.com/i/status/1234567890123456789", "x"),
        ("https://jav.guru/123456/sample-video-slug/", "javguru"),
        ("https://www.pornhub.com/view_video.php?viewkey=ph654321", "pornhub"),
        ("https://www.xvideos.com/video.abc123/sample_title", "xvideos"),
        ("https://xhamster.com/videos/sample-video-123456", "xhamster"),
        ("https://spankbang.com/abcde/video/sample+title", "spankbang"),
        ("https://www.eporner.com/video-AbCdEf12345/sample-title/", "eporner"),
        ("https://sulasok.mom/sample-video-slug/", "sulasok"),
        ("https://sulasokvid.icu/watch.php?id=DtwiJLHism&s=vidara", "sulasok"),
    ];

    for (u, expected_platform) in valid {
        let (platform, normalized) = validate_media_url(u).unwrap_or_else(|e| {
            panic!("Expected valid URL `{u}` to pass, got error: {e}");
        });
        assert_eq!(platform, expected_platform);
        assert!(normalized.starts_with("https://"));
        assert_eq!(detect_platform(u), Some(expected_platform));
    }
}

// ============================================================================
// 2. Command & Argument Injection Tests (Subprocess Wrappers & Inputs)
// ============================================================================

#[test]
fn rejects_cli_option_and_control_char_injection_in_urls() {
    let injection_urls = [
        "--exec=whoami",
        "--config-locations=\\\\attacker\\share\\evil.conf",
        "-f best https://www.youtube.com/watch?v=1",
        "-o C:\\evil.bat",
        "; ls",
        "$(whoami)",
        "`id`",
        "https://www.youtube.com/watch?v=1\n--exec=calc",
        "https://www.youtube.com/watch?v=1\r\n--exec=calc",
        "https://www.youtube.com/watch?v=1\0--exec=calc",
    ];

    for payload in injection_urls {
        assert!(
            validate_media_url(payload).is_err(),
            "Injection URL payload should be rejected: {payload:?}"
        );
    }
}

#[test]
fn subprocess_arg_builders_isolate_url_after_double_dash_and_never_use_shell() {
    let tricky_urls = [
        "https://www.youtube.com/watch?v=jNQXAC9IVRw&q=;ls",
        "https://www.youtube.com/watch?v=jNQXAC9IVRw&q=$(whoami)",
        "https://www.youtube.com/watch?v=jNQXAC9IVRw&q=`id`",
    ];

    let mut settings = AppSettings::default();
    settings.speed_limit = "2M".to_string();
    settings.cookie_mode = CookieMode::Browser;
    settings.cookie_browser = CookieBrowser::Firefox;

    for raw in tricky_urls {
        let (_, validated) = validate_media_url(raw).unwrap();

        let analyze_args = build_analyze_args(&validated, &settings);
        let len = analyze_args.len();
        assert_eq!(analyze_args[len - 2], "--");
        assert_eq!(analyze_args[len - 1], validated);
        assert!(analyze_args.contains(&"-4".to_string()));
        assert!(analyze_args.contains(&"--dump-single-json".to_string()));

        let item = sample_video_item(&validated);
        let dl_args = build_download_args(
            &item,
            &validated,
            Path::new(r"C:\Temp\job-1"),
            Path::new(r"C:\Temp\ffmpeg"),
            &settings,
        )
        .unwrap();
        let dlen = dl_args.len();
        assert_eq!(dl_args[dlen - 2], "--");
        assert_eq!(dl_args[dlen - 1], validated);
        assert!(dl_args.contains(&"Merger+ffmpeg:-c copy".to_string()));
        assert!(!dl_args
            .iter()
            .any(|a| a == "--recode-video" || a == "-x" || a == "--extract-audio"));
        assert!(dl_args.windows(2).any(|w| w == ["--limit-rate", "2M"]));
        assert!(dl_args
            .windows(2)
            .any(|w| w == ["--cookies-from-browser", "firefox"]));
    }

    let cmd = hidden_command(Path::new(r"C:\Tools\yt-dlp.exe"));
    let prog = cmd
        .as_std()
        .get_program()
        .to_string_lossy()
        .to_ascii_lowercase();
    assert!(prog.ends_with("yt-dlp.exe"));
    assert!(!prog.contains("cmd.exe"));
    assert!(!prog.contains("powershell"));
}

#[test]
fn download_args_reject_injected_format_ids_and_subtitle_langs() {
    let settings = AppSettings::default();
    let base_url = "https://www.youtube.com/watch?v=jNQXAC9IVRw";

    let bad_format_ids = [
        "; ls",
        "$(whoami)",
        "`id`",
        "137; calc.exe",
        "137 | whoami",
        "--exec=calc",
        "-f",
        "137\n--exec=calc",
        "../../137",
        "",
    ];

    for bad in bad_format_ids {
        assert!(
            validate_format_id(bad).is_err(),
            "format_id should fail: {bad:?}"
        );

        let mut item = sample_video_item(base_url);
        item.format_id = bad.to_string();
        assert!(
            build_download_args(&item, base_url, Path::new("t"), Path::new("f"), &settings)
                .is_err(),
            "build_download_args should reject bad format_id: {bad:?}"
        );

        let mut item_audio = sample_video_item(base_url);
        item_audio.paired_audio_id = Some(bad.to_string());
        assert!(
            build_download_args(
                &item_audio,
                base_url,
                Path::new("t"),
                Path::new("f"),
                &settings
            )
            .is_err(),
            "build_download_args should reject bad paired_audio_id: {bad:?}"
        );
    }

    let bad_sub_langs = [
        "; ls",
        "$(whoami)",
        "`id`",
        "--exec=calc",
        "-s",
        "en/../../evil",
        "en|calc",
        "",
    ];

    for bad in bad_sub_langs {
        assert!(
            validate_sub_lang(bad).is_err(),
            "sub_lang should fail: {bad:?}"
        );

        let item = DownloadSelectionItem {
            kind: "subtitle".to_string(),
            url: base_url.to_string(),
            title: "Sub".to_string(),
            platform: "youtube".to_string(),
            format_id: "sub:MANUAL:en:vtt".to_string(),
            paired_audio_id: None,
            is_progressive: true,
            target_ext: "vtt".to_string(),
            sub_lang: Some(bad.to_string()),
            sub_is_auto: false,
            label: "EN VTT".to_string(),
            estimated_bytes: None,
            referer: None,
        };
        assert!(
            build_download_args(&item, base_url, Path::new("t"), Path::new("f"), &settings)
                .is_err(),
            "build_download_args should reject bad sub_lang: {bad:?}"
        );
    }
}

#[test]
fn download_args_enforce_strict_no_reencode_for_audio_and_subtitles() {
    let settings = AppSettings::default();
    let url = "https://www.youtube.com/watch?v=jNQXAC9IVRw";

    let audio_item = DownloadSelectionItem {
        kind: "audio".to_string(),
        url: url.to_string(),
        title: "Track".to_string(),
        platform: "youtube".to_string(),
        format_id: "251".to_string(),
        paired_audio_id: None,
        is_progressive: true,
        target_ext: "webm".to_string(),
        sub_lang: None,
        sub_is_auto: false,
        label: "160k OPUS".to_string(),
        estimated_bytes: None,
        referer: None,
    };
    let audio_args =
        build_download_args(&audio_item, url, Path::new("t"), Path::new("f"), &settings).unwrap();
    assert!(audio_args.windows(2).any(|w| w == ["-f", "251"]));
    assert!(!audio_args
        .iter()
        .any(|a| a == "-x" || a == "--extract-audio" || a == "--audio-format"));

    let sub_item = DownloadSelectionItem {
        kind: "subtitle".to_string(),
        url: url.to_string(),
        title: "Track".to_string(),
        platform: "youtube".to_string(),
        format_id: "sub:AUTO:en:vtt".to_string(),
        paired_audio_id: None,
        is_progressive: true,
        target_ext: "vtt".to_string(),
        sub_lang: Some("en-US".to_string()),
        sub_is_auto: true,
        label: "EN AUTO".to_string(),
        estimated_bytes: None,
        referer: None,
    };
    let sub_args =
        build_download_args(&sub_item, url, Path::new("t"), Path::new("f"), &settings).unwrap();
    assert!(sub_args.contains(&"--skip-download".to_string()));
    assert!(sub_args.contains(&"--write-auto-subs".to_string()));
    assert!(sub_args.windows(2).any(|w| w == ["--sub-langs", "en-US"]));
    assert_eq!(sub_args[sub_args.len() - 2], "--");
}

#[test]
fn sanitizes_command_injection_and_traversal_payloads_in_filenames_and_settings() {
    let tricky_titles = [
        "../../etc/passwd",
        "..\\..\\Windows\\System32\\cmd.exe",
        "Wait... What Happened?!",
        "clip; ls | calc > out.txt",
        "$(whoami) `id` <tag>",
        "CON",
        "nul",
        "LPT9",
        "   ...   ",
        "a\0b\nc\rd",
    ];

    for raw in tricky_titles {
        let cleaned = sanitize_filename(raw, 110);
        assert!(!cleaned.is_empty());
        assert!(!cleaned.contains(".."));
        assert!(!cleaned.contains('/'));
        assert!(!cleaned.contains('\\'));
        assert!(!cleaned.contains('\0'));
        assert!(!cleaned.contains('|'));
        assert!(!cleaned.contains('>'));
        assert!(!cleaned.contains('<'));
        assert!(!cleaned.contains(':'));
        assert!(!cleaned.ends_with('.'));
    }

    for bad_rate in [
        "; ls",
        "$(whoami)",
        "`id`",
        "5M; calc",
        "--exec",
        "-10M",
        "0",
        "NaN",
        "inf",
    ] {
        assert_eq!(
            sanitize_speed_limit(bad_rate),
            "",
            "speed_limit should sanitize to empty for: {bad_rate}"
        );
    }

    assert_eq!(
        sanitize_hex_color("red; background:url(x)", "#FF4522"),
        "#FF4522"
    );
    assert_eq!(sanitize_hex_color("#123456", "#000000"), "#123456");

    let mut s = AppSettings::default();
    assert!(cookie_args(&s).is_empty());
    s.cookie_mode = CookieMode::File;
    s.cookie_file_path = "   ".to_string();
    assert!(cookie_args(&s).is_empty());
}

// ============================================================================
// 3. Path Traversal & Arbitrary File Write End-to-End Tests
// ============================================================================

#[test]
fn blocks_path_traversal_and_executable_extensions() {
    let dangerous_exts = [
        "../../evil.bat",
        "..\\..\\Startup\\pwn.cmd",
        "mp4/../../evil.exe",
        "exe",
        "EXE",
        "bat",
        "cmd",
        "ps1",
        "vbs",
        "js",
        "lnk",
        "scr",
        "hta",
        "dll",
        "msi",
        "com",
        "pif",
        "mp4;ls",
        "$(whoami)",
        "",
    ];

    for ext in dangerous_exts {
        assert_eq!(
            sanitize_media_extension(ext),
            "bin",
            "Dangerous extension `{ext}` must collapse to `bin`"
        );
    }

    let safe_exts = [
        "mp4", "webm", "mkv", "m4a", "opus", "vtt", "srt", "MP4", ".webm",
    ];
    for ext in safe_exts {
        let out = sanitize_media_extension(ext);
        assert_ne!(out, "bin");
        assert!(!out.contains('/'));
        assert!(!out.contains('\\'));
        assert!(!out.contains(".."));
    }

    let base = Path::new(r"C:\Users\demo\Downloads\Clipperino");
    assert!(ensure_contained_dest(base, &base.join("video [1080p].mp4")).is_ok());
    assert!(ensure_contained_dest(base, &base.join(r"..\escaped.mp4")).is_err());
    assert!(ensure_contained_dest(base, &base.join(r"..\..\Windows\evil.exe")).is_err());
    assert!(ensure_contained_dest(base, &base.join(r"nested\file.mp4")).is_err());
    assert!(ensure_contained_dest(base, Path::new(r"\\attacker\share\evil.mp4")).is_err());
}

#[tokio::test]
async fn finalize_output_file_neutralizes_traversal_title_and_executable_payload() {
    let root = std::env::temp_dir().join(format!("clipperino-sec-e2e-{}", Uuid::new_v4()));
    let temp_dir = root.join("temp");
    let output_dir = root.join("output");
    tokio::fs::create_dir_all(&temp_dir).await.unwrap();
    tokio::fs::create_dir_all(&output_dir).await.unwrap();

    tokio::fs::write(temp_dir.join("payload.exe"), b"MZ-fake-payload")
        .await
        .unwrap();

    let hostile_item = DownloadSelectionItem {
        kind: "video".to_string(),
        url: "https://www.youtube.com/watch?v=jNQXAC9IVRw".to_string(),
        title: "../../; ls $(whoami) `id`".to_string(),
        platform: "youtube".to_string(),
        format_id: "137".to_string(),
        paired_audio_id: None,
        is_progressive: true,
        target_ext: r"..\..\Startup\evil.bat".to_string(),
        sub_lang: None,
        sub_is_auto: false,
        label: r"..\pwn.cmd".to_string(),
        estimated_bytes: None,
        referer: None,
    };

    let mgr = DownloadManager::new(4, None);
    let (final_path, size) = mgr
        .finalize_output_file(&temp_dir, &output_dir, &hostile_item)
        .await
        .unwrap();

    assert_eq!(size, 15);
    assert_eq!(final_path.parent(), Some(output_dir.as_path()));
    assert_eq!(final_path.extension().and_then(|e| e.to_str()), Some("bin"));
    assert!(final_path.is_file());

    let stem = final_path.file_stem().unwrap().to_str().unwrap();
    let second = allocate_unique_path(&output_dir, stem, "bin");
    assert_ne!(second, final_path);
    assert_eq!(second.parent(), Some(output_dir.as_path()));

    let _ = tokio::fs::remove_dir_all(&root).await;
}

#[tokio::test]
async fn history_loader_drops_path_traversal_task_ids() {
    let root = std::env::temp_dir().join(format!("clipperino-hist-sec-{}", Uuid::new_v4()));
    tokio::fs::create_dir_all(&root).await.unwrap();
    let hist_file = root.join("history.json");

    let valid_id = Uuid::new_v4().to_string();
    let bad_ids = [
        "../../",
        r"..\..\Windows\Temp",
        "../clipperino-jobs",
        "job-../../etc",
        "1234; ls",
        "$(whoami)",
        "",
    ];

    let mut entries: Vec<serde_json::Value> = bad_ids
        .iter()
        .map(|id| {
            serde_json::json!({
                "state": {
                    "taskId": id,
                    "title": "Bad",
                    "platform": "youtube",
                    "kind": "video",
                    "label": "1080p",
                    "policyTag": "DIRECT",
                    "status": "error",
                    "progress": 0.0,
                    "downloadedBytes": 0,
                    "totalBytes": null,
                    "speedText": "--",
                    "etaText": "--",
                    "outputPath": null,
                    "error": null,
                    "createdAtMs": 0,
                    "canRetry": true
                },
                "item": null
            })
        })
        .collect();

    entries.push(serde_json::json!({
        "state": {
            "taskId": valid_id,
            "title": "Legitimate",
            "platform": "youtube",
            "kind": "video",
            "label": "1080p",
            "policyTag": "DIRECT",
            "status": "completed",
            "progress": 100.0,
            "downloadedBytes": 100,
            "totalBytes": 100,
            "speedText": "--",
            "etaText": "00:00",
            "outputPath": null,
            "error": null,
            "createdAtMs": 1,
            "canRetry": false
        },
        "item": null
    }));

    tokio::fs::write(&hist_file, serde_json::to_string(&entries).unwrap())
        .await
        .unwrap();

    let mgr = DownloadManager::new(4, Some(hist_file));
    let tasks = mgr.list_tasks().await;
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].task_id, valid_id);

    let _ = tokio::fs::remove_dir_all(&root).await;
}

// ============================================================================
// 4. Sidecar Integrity & Concurrency Limiter Edge Cases
// ============================================================================

#[test]
fn sidecar_system32_resolution_and_sha256_verification() {
    let curl = resolve_system32_binary("curl.exe");
    let taskkill = resolve_system32_binary("taskkill.exe");
    #[cfg(windows)]
    {
        assert!(curl.is_absolute());
        assert!(taskkill.is_absolute());
        assert!(curl
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(r"\system32\curl.exe"));
        assert!(taskkill
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(r"\system32\taskkill.exe"));
    }

    let f = std::env::temp_dir().join(format!("clipperino-sha-{}.bin", Uuid::new_v4()));
    std::fs::write(&f, b"").unwrap();
    let empty_hash = sha256_file_hex(&f).unwrap();
    assert_eq!(
        empty_hash,
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    let _ = std::fs::remove_file(&f);

    let manifest =
        "E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855 *yt-dlp.exe\r\n";
    assert_eq!(
        parse_sha256sums(manifest, "yt-dlp.exe").as_deref(),
        Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
    );
}

#[tokio::test]
async fn concurrency_limiter_clamps_and_resizes_safely() {
    let limiter = ConcurrencyLimiter::new(0);
    let p1 = limiter.acquire_owned().await.unwrap();
    limiter.set_limit(3).await;
    let p2 = limiter.acquire_owned().await.unwrap();
    let p3 = limiter.acquire_owned().await.unwrap();
    limiter.set_limit(1).await;
    drop(p1);
    drop(p2);
    drop(p3);
    limiter.set_limit(99).await;
    let mut held = Vec::new();
    for _ in 0..8 {
        held.push(limiter.acquire_owned().await.unwrap());
    }
    assert_eq!(held.len(), 8);
}

#[test]
fn enforces_ignore_config_and_playlist_items_in_all_subprocess_builders() {
    let settings = AppSettings::default();
    let url = "https://www.youtube.com/watch?v=jNQXAC9IVRw";

    let analyze_args = build_analyze_args(url, &settings);
    assert_eq!(analyze_args.first().map(String::as_str), Some("--ignore-config"));
    assert!(analyze_args.windows(2).any(|w| w == ["--playlist-items", "1"]));

    let item = sample_video_item(url);
    let dl_args = build_download_args(&item, url, Path::new("t"), Path::new("f"), &settings).unwrap();
    assert_eq!(dl_args.first().map(String::as_str), Some("--ignore-config"));
    assert!(dl_args.windows(2).any(|w| w == ["--playlist-items", "1"]));
}

#[test]
fn upgrades_http_rejects_nonstandard_ports_and_blocks_profiles_or_search() {
    // Plaintext http:// is upgraded to https:// so cookies are never sent cleartext
    let (plat, upgraded) = validate_media_url("http://www.youtube.com/watch?v=jNQXAC9IVRw").unwrap();
    assert_eq!(plat, "youtube");
    assert!(upgraded.starts_with("https://"));

    let (_, upgraded_port80) =
        validate_media_url("http://www.youtube.com:80/watch?v=jNQXAC9IVRw").unwrap();
    assert!(upgraded_port80.starts_with("https://www.youtube.com/watch"));

    let blocked = [
        // Non-standard ports
        "https://www.youtube.com:8443/watch?v=jNQXAC9IVRw",
        "http://www.youtube.com:22/watch?v=jNQXAC9IVRw",
        "https://www.twitch.tv:8080/videos/123456789",
        // YouTube search / hashtag / bare live
        "https://www.youtube.com/results?search_query=music",
        "https://www.youtube.com/hashtag/coding",
        "https://www.youtube.com/live",
        // Facebook profiles & homepages
        "https://www.facebook.com/",
        "https://www.facebook.com/someuser",
        "https://fb.watch/",
        // Instagram profiles & homepages
        "https://www.instagram.com/",
        "https://www.instagram.com/someuser/",
        // TikTok profiles, search, explore, live
        "https://www.tiktok.com/",
        "https://www.tiktok.com/@creator",
        "https://www.tiktok.com/@creator/live",
        "https://www.tiktok.com/search?q=test",
        // X / Twitter profiles, home, search
        "https://x.com/",
        "https://x.com/home",
        "https://x.com/someuser",
        "https://x.com/search?q=clipperino",
        // jav.guru listings, categories, tags, search
        "https://jav.guru/",
        "https://jav.guru/category/censored/",
        "https://jav.guru/tag/subtitled/",
        "https://jav.guru/?s=query",
        // 18+ site homepages, categories, channels, searches
        "https://www.pornhub.com/",
        "https://www.pornhub.com/video/search?search=test",
        "https://www.xvideos.com/",
        "https://www.xvideos.com/tags/test",
        "https://xhamster.com/",
        "https://xhamster.com/categories/test",
        "https://spankbang.com/",
        "https://spankbang.com/s/test/",
        "https://www.eporner.com/",
        "https://www.eporner.com/cat/hd-1080p/",
        "https://sulasok.mom/",
        "https://sulasok.mom/category/pinay/",
        "https://sulasokvid.icu/?s=test",
    ];
    for u in blocked {
        assert!(
            validate_media_url(u).is_err(),
            "Expected URL to be rejected: {u}"
        );
    }
}

#[test]
fn validates_javguru_embed_referer_and_blocks_ssrf_or_forged_referers() {
    let settings = AppSettings::default();
    let valid_javguru_item = DownloadSelectionItem {
        kind: "video".to_string(),
        url: "https://cdn.example-embed.net/e/abc123".to_string(),
        title: "Sample JAV".to_string(),
        platform: "javguru".to_string(),
        format_id: "hls-1080".to_string(),
        paired_audio_id: None,
        is_progressive: true,
        target_ext: "mp4".to_string(),
        sub_lang: None,
        sub_is_auto: false,
        label: "1080p MP4".to_string(),
        estimated_bytes: None,
        referer: Some("https://jav.guru/123456/sample-video/".to_string()),
    };

    let (plat, embed_url, ref_opt) = validate_download_item_url(&valid_javguru_item).unwrap();
    assert_eq!(plat, "javguru");
    assert_eq!(embed_url, "https://cdn.example-embed.net/e/abc123");
    assert_eq!(
        ref_opt.as_deref(),
        Some("https://jav.guru/123456/sample-video/")
    );

    let args = build_download_args(
        &valid_javguru_item,
        &embed_url,
        Path::new("t"),
        Path::new("f"),
        &settings,
    )
    .unwrap();
    assert!(args
        .windows(2)
        .any(|w| w == ["--referer", "https://jav.guru/123456/sample-video/"]));
    assert_eq!(args[args.len() - 2], "--");
    assert_eq!(args[args.len() - 1], "https://cdn.example-embed.net/e/abc123");

    // Forged non-jav.guru referer must fail
    let mut forged_ref = valid_javguru_item.clone();
    forged_ref.referer = Some("https://www.youtube.com/watch?v=jNQXAC9IVRw".to_string());
    assert!(validate_download_item_url(&forged_ref).is_err());

    // SSRF embed targets with a valid jav.guru referer must fail
    for ssrf_embed in [
        "http://127.0.0.1/e/1",
        "https://169.254.169.254/latest/meta-data/",
        "https://localhost/e/1",
        "https://192.168.1.10/e/1",
        "file:///etc/passwd",
        "https://cdn.example-embed.net:8443/e/1",
    ] {
        let mut bad = valid_javguru_item.clone();
        bad.url = ssrf_embed.to_string();
        assert!(
            validate_download_item_url(&bad).is_err(),
            "SSRF embed URL should fail: {ssrf_embed}"
        );
    }

    // Missing referer with arbitrary non-allowlisted host must fail
    let mut no_ref = valid_javguru_item.clone();
    no_ref.referer = None;
    assert!(validate_download_item_url(&no_ref).is_err());
}
