# Security Policy

## Supported Versions

Security fixes are maintained for the latest release of **Clipperino** (`v0.1.x`, Windows x64).

---

## Reporting a Vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.

Instead, report vulnerabilities privately via GitHub Security Advisories on [`klyde1101/Clipperino`](https://github.com/klyde1101/Clipperino/security/advisories/new) with:
1. Affected file(s), component, or IPC command
2. Reproduction steps or minimal proof-of-concept input
3. Observed impact and suggested remediation (if known)

You will receive an acknowledgment as soon as possible, and validated fixes are shipped with regression tests before public disclosure.

---

## Security Architecture & Trust Boundaries

Clipperino treats all pasted URLs, clipboard text, remote media metadata (`yt-dlp` JSON), and persisted history files as untrusted input.

### 1. Subprocess Isolation & Command-Injection Prevention
- **Zero shell invocation**: All subprocesses (`yt-dlp`, `ffmpeg`, `taskkill.exe`, `curl.exe`) execute via discrete `Command::args(...)` arrays — never via `cmd.exe`, `powershell`, or shell strings.
- **Hidden Windows processes**: Every subprocess sets `CREATE_NO_WINDOW` (`0x0800_0000`).
- **Config & option-injection barriers**:
  - Every `yt-dlp` call passes `--ignore-config` (preventing local/user `yt-dlp.conf` flag injection such as `--exec` or `--recode-video`) and places `--` strictly before the validated URL.
  - `format_id` and `sub_lang` values are allowlist-validated (`validate_format_id`, `validate_sub_lang`) both during JSON parsing and before download/retry dispatch.
  - `cookie_file_path` rejects leading `-`, control characters, and nonexistent files before passing `--cookies`.
- **System binary pinning**: `taskkill.exe` and `curl.exe` resolve explicitly from `%SystemRoot%\System32` (`resolve_system32_binary`) to prevent CWD/application-directory binary planting.
- **Process-tree teardown**: Task cancellation, watchdog kills, and window-close teardown terminate entire child process trees via `System32\taskkill.exe /F /T /PID <pid>` plus a `RunEvent::Exit` synchronous kill fallback.

### 2. SSRF & URL Validation
- **Strict platform allowlist (`validate_media_url`)**: Only **YouTube**, **Twitch**, **Facebook**, **Instagram**, **TikTok**, **X**, **jav.guru**, **Sulasok TV** (`sulasok.mom`, `sulasokvid.icu`, `sulasok.tv`), **PornHub**, **XVideos**, **XHamster**, **SpankBang**, and **Eporner** hosts are permitted; loopback, RFC1918, CGNAT, cloud metadata (`169.254.169.254`), `file://`, `ftp://`, `javascript:`, embedded credentials (`user:pass@`), and arbitrary domains are rejected.
- **`jav.guru` & Sulasok TV embed resolver hardening (`src-tauri/src/javguru.rs`, `validate_download_item_url`)**: Verifies target host DNS is public before fetching, uses pinned `System32\curl.exe` (`--proto =https --proto-redir =https --max-redirs 3` for HTML pages with a hard `4 MiB` async stdout cap; no redirects and a `256 KiB` cap for Vidara `/api/stream` JSON), detects Cloudflare/CAPTCHA anti-bot gates and fails cleanly (never bypassing them), requires both a validated matching-platform `--referer` and an HTTPS standard-port embed URL, and runs async `tokio::net::lookup_host` (`verify_embed_host_is_public`) before analysis/download/retry to block DNS-rebinding or non-public IP targets.
- **Transport & port enforcement**: Plaintext `http://` URLs are upgraded to `https://` (preventing cleartext cookie/session exposure), and non-standard ports (`!= 80 / 443`) are rejected.
- **Thumbnail URL validation (`validate_thumbnail_url`)**: Requires `https://` and blocks `localhost`, `.local`, `.internal`, and non-public IPv4/IPv6 ranges.
- **WebView2 CSP**: Strict Content Security Policy in `src-tauri/tauri.conf.json` restricts script, font, and IPC origins.

### 3. Single-VOD-Only & Rate-Limit Enforcement
- **Single-VOD-only policy**: Pure playlists (`/playlist`), channels (`/@handle`, `/channel/`, `/c/`, `/user/`, bare `twitch.tv/<channel>`), feeds, search/hashtag/category/tag listings, and social/18+ profile or homepage URLs are rejected at URL validation. Active livestreams (`is_live`) and scheduled premieres (`is_upcoming`) are rejected during metadata parsing, while finished VODs (`was_live` / `post_live`) are allowed. All `yt-dlp` calls also pass `--no-playlist --playlist-items 1` as a backend safety net.
- **Rate limiting & pacing**:
  - `analyze_url` enforces a `2s` cooldown (checked after URL validation so invalid inputs never consume the window).
  - **Safe Host Pacing** (default ON) caps concurrent downloads at `3` per platform (including subtitles), keyed strictly on the server-validated platform (`&'static str`) — never untrusted IPC strings.
  - `--sleep-requests 1` is automatically added whenever cookies are actually configured and passed.

### 4. File-Size, Disk, Memory & Filesystem Containment Caps
- **Max File Size Cap**: Default `8 GB` (`0` = unlimited, UI presets `2/4/8/16/32 GB / MAX`, backend cap `256 GB`), enforced both via `yt-dlp --max-filesize` and live cumulative byte monitoring across two-leg DASH streams.
- **Disk-space preflight**: Verifies destination volume free space via `GetDiskFreeSpaceExW` before starting downloads (`>= 2× estimatedBytes + 512 MiB`, `>= 1 GiB` when size is unknown, minimum `512 MiB` floor).
- **Bounded streaming & watchdogs**:
  - `analyze_url` caps `yt-dlp` stdout at `16 MiB` and stderr at `256 KiB` with a `45s` timeout.
  - Download output parsing caps lines at `64 KiB`, retains a 12-line newest-stderr ring buffer, and enforces a `90s` zero-progress stall watchdog and `10 min` remux ceiling.
- **Path traversal & write containment**:
  - Per-task staging runs inside Windows-hidden `<output_dir>/.clipperino-tmp/job-<uuid>/` with 5-attempt backoff cleanup (~3s) and a startup stale-job sweep.
  - Final extensions pass a strict media/subtitle allowlist (`sanitize_media_extension`, blocking `.exe`/`.bat`/`.ps1`/`.lnk`), filenames collapse `..` and Windows reserved names (`sanitize_filename`), and `ensure_contained_dest` verifies final paths remain strictly inside `output_dir`.
  - `history.json`, `cancel_download`, and `retry_download` require valid UUID `task_id` values; `settings.json` and `history.json` use atomic temp-file + rename writes.

### 5. Sidecar & Updater Integrity
- **In-app `yt-dlp` updater (`src-tauri/src/sidecar.rs`)**: Updates only bundled sidecars (`resolve_bundled_sidecar_path`), pins `System32\curl.exe` with `--proto =https --proto-redir =https` and `--max-filesize` (`1 MiB` metadata / `100 MiB` binary), downloads directly into the bundled sidecar directory (never `%TEMP%`), verifies streaming `64 KiB` SHA-256 against GitHub's pinned `SHA2-256SUMS` before executing `--version`, and swaps via rollback-safe atomic rename.
- **Dev/CI sidecar bootstrap (`scripts/fetch-sidecars.ps1`)**: Uses the same `System32\curl.exe` HTTPS-only + `--max-filesize` + private-directory staging + SHA-256 verification against upstream `SHA2-256SUMS` (`yt-dlp`) and `checksums.sha256` (`BtbN/FFmpeg-Builds`).
- **Dev `ffmpeg.exe` shim**: Staged in `app_local_data_dir()/ffmpeg-shim/<hash12>/` (never `%TEMP%`) with streaming SHA-256 verification and session caching.
- **App auto-updater**: Tauri v2 `tauri-plugin-updater` verifies Minisign signatures using the embedded public key in `src-tauri/tauri.conf.json`.
