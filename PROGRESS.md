# PROGRESS.md — Clipperino Development Tracker

> **Last Updated**: 2026-12-12 05:10 (+08:00)  
> **Current Phase**: `v0.1.2` Pre-Commit Audited, Archify Regenerated & Docs Synced (`53/53` Tests Passing — 44 Rust + 9 Frontend)  
> **Sync Rule**: Update this file after every meaningful change so all AI tools and contributors share an exact picture of what is built, verified, and remaining. See [`AGENTS.md`](./AGENTS.md) for architecture and non-negotiable constraints.

---

## 1. Current Status Snapshot

| Area | Status | Notes |
|---|---|---|
| Toolchain & Prerequisites | **Done** | Node `v26.14.0`, pnpm `10.28.0`, Rust `1.100.1`, Cargo `1.100.1`, VS 2022 Build Tools (`MSVC 14.44.35207` + Windows SDK `10.0.26100.0`), WebView2 `158.0.4370.61` |
| Sidecar Binaries | **Done** | `yt-dlp-x86_64-pc-windows-msvc.exe` (`2026.12.06`) & `ffmpeg-x86_64-pc-windows-msvc.exe` (`N-129786`) verified via `scripts/fetch-sidecars.ps1` |
| Tauri v2 + React + Tailwind v4 Scaffold | **Done** | `package.json`, `vite.config.ts`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` (`com.clipperino.desktop`, `v0.1.2`), capabilities, app icons |
| Rust Backend Engine | **Done** | 13-platform single-VOD engine (`YouTube`, `Twitch`, `Facebook`, `Instagram`, `TikTok`, `X`, `jav.guru` & `Sulasok TV` custom embed/Vidara resolver + `--referer` + bounded `curl.exe` + DNS-public SSRF/anti-bot guards, `PornHub`, `XVideos`, `XHamster`, `SpankBang`, `Eporner`), hidden Windows processes (`CREATE_NO_WINDOW`), `--ignore-config`, `--no-playlist --playlist-items 1`, conditional `--js-runtimes node`, process-tree cancellation (`System32\taskkill /F /T`), global Tokio `Semaphore` (1–8) + Safe Host Pacing (max 3/site), `2s` analysis cooldown, `8 GB` default max file size + disk preflight, hidden `.clipperino-tmp` staging, `90s` stall & `10m` remux watchdogs, strict no-reencode policy, browser & `cookies.txt` support |
| Swiss Style UI Frontend | **Done** | Scaled typography (`17.5px` root + `rem` badges), Dark/Light toggle, 6 color theme presets + custom hex color picker (`--accent-fg` auto-contrast), minimalist TopBar + GitHub button, brand-colored badges for all 13 platforms, bundled IBM Plex Sans & IBM Plex Mono (`tabular-nums`), 0–2px radius, exposed 1px hairlines, 3-column multi-select, live transfer queue, presets + synced speed-limit slider, window-focus clipboard auto-detect |
| Live End-to-End Runtime QA | **Done** | User verified live analysis, downloads, clipboard auto-detect, and theme toggle; `v0.1.1-beta.1` published on GitHub Releases |
| Release Build & Windows Installers (`v0.1.1-beta.1`) | **Done** | Automated CI `.msi`, NSIS `.exe`, and portable `.zip`/`.7z` published on GitHub Releases (`v0.1.2-beta.1` ready to tag) |
| Open-Source GitHub Packaging | **Done** | `LICENSE` (GPL-3.0), `SECURITY.md`, SHA-256-hardened `scripts/fetch-sidecars.ps1`, `.github/workflows/release.yml`, `CONTRIBUTING.md`, `AGENTS.md`, `README.md` |

---

## 2. Completed Milestones

- [x] **M1 — Environment & Sidecars**
  - Installed `Rustlang.Rustup` (`rustc 1.100.1` / `cargo 1.100.1`) and `Microsoft.VisualStudio.2022.BuildTools` (`VCTools 14.44.35207` + Windows SDK `10.0.26100.0`).
  - Downloaded and verified `yt-dlp` (`2026.12.06`) and `ffmpeg` (`N-129786`) sidecars in `src-tauri/binaries/`.
  - Generated full Tauri icon set in `src-tauri/icons/`.
- [x] **M2 — Rust Download & Analysis Engine (`src-tauri/src/`)**
  - `sidecar.rs`: Cross-layout sidecar resolver, `CREATE_NO_WINDOW` (`0x0800_0000`) helper, Windows process-tree killer (`taskkill /F /T /PID`), sidecar version diagnostics.
  - `settings.rs`: Persistent JSON settings in `app_config_dir()`, speed-limit sanitizer (`sanitize_speed_limit`), and yt-dlp cookie flag builder (`--cookies-from-browser` / `--cookies`).
  - `analyzer.rs`: Single-VOD validator (YouTube / Twitch / Facebook / Instagram, `https` upgrade, standard ports only, rejects playlists/channels/search/profiles & `is_live`/`is_upcoming`) + bounded `yt-dlp --ignore-config -4 --socket-timeout 15 --no-playlist --playlist-items 1 --dump-single-json` parser (conditional `--js-runtimes node`, 16 MiB cap, 45s timeout) producing 3 clean format lists with compatible audio pairing for lossless DASH `-c copy` remuxing.
  - `downloader.rs`: Dynamic global Tokio `Semaphore` (`1–8`, default `4`) + Safe Host Pacing (`max 3/site`), `--limit-rate` speed cap, `8 GB` default max file size cap (`--max-filesize` + live cumulative DASH byte check), disk-space preflight, hidden same-drive staging (`<output_dir>/.clipperino-tmp/job-<task_id>/`), cached SHA-256 `ffmpeg.exe` shim, `90s` stall & `10m` remux watchdogs, real-time progress + `[Merger]` remux streaming, lock-protected collision-free atomic placement, backoff cleanup + startup sweep.
  - `lib.rs` & `models.rs`: 16 Tauri commands, `2s` `analyze_url` cooldown, `RunEvent::Exit` sync PID kill, and `download-progress` event emitter.
- [x] **M3 — Swiss Style Frontend (`src/`)**
  - `index.css` & `main.tsx`: Offline `@fontsource/ibm-plex-sans` + `@fontsource/ibm-plex-mono`, Dark & Light theme variables, `tabular-nums`, crisp square scrollbars.
  - `TopBar.tsx`: Minimalist Swiss bar with brand mark, cookie status indicator, 1-click `LIGHT` / `DARK` toggle, and settings button.
  - `FormatMatrix.tsx`: 3-column Swiss multi-select (`01 VIDEO`, `02 AUDIO ONLY`, `03 SUBTITLES`) with `PROGRESSIVE` / `REMUX -C COPY` / `RAW STREAM` / `MANUAL` / `AUTO` badges and inline subtitle language filter.
  - `TransferQueue.tsx`: Expandable bottom transfer dock with 2px vermilion progress tracks, tabular byte/speed/ETA metrics, per-task Cancel, Cancel All, Clear Finished, Open File, and Reveal in Explorer.
  - `SettingsDrawer.tsx`: Destination folder browser, 1–8 concurrency grid + Safe Host Pacing toggle, 20-stop speed-limit slider synced with presets + Max File Size Cap selector, 6 Swiss color presets + custom color pickers, cookies (`Disabled` / `Browser: Firefox, Edge, Chrome, Brave` / `cookies.txt`), clipboard auto-detect toggle, customizable keyboard shortcuts, sidecar & app updaters.
  - `App.tsx`: Paste + debounced window-focus clipboard auto-detect (`onFocusChanged` + DOM `focus`), brand-colored platform badges (YouTube `#FF0000`, Twitch `#9146FF`, Facebook `#1877F2`, Instagram `#E1306C`), clickable `CANCEL` during analysis, media metadata strip, sticky dispatch bar.
- [x] **M4 — Live QA & `v0.1.1` Release + OSS Packaging**
  - Fixed indefinite `ANALYZING` hang (`-4`, `--socket-timeout 15`, `--js-runtimes node`, 45s timeout, `cancel_analysis`) and focus double-spawn race.
  - Completed live QA verification.
  - Applied UI refinements, added Twitch support and download speed limit (`--limit-rate`).
  - Added open-source files (`LICENSE` GPL-3.0, `scripts/fetch-sidecars.ps1`, `.github/workflows/release.yml`, `CONTRIBUTING.md`).
  - Bumped version to `0.1.1` and built verified `clipperino.exe`, `.msi`, and NSIS installers.

---

## 3. Remaining Tasks & Optional Backlog

All required MVP and open-source release tasks for `v0.1.1` are complete. Optional post-release backlog:

- [ ] **GitHub Publication & Release Tag**:
  - *(Done)* Configured `plugins.updater.endpoints` in `src-tauri/tauri.conf.json` to `https://github.com/klyde1101/Clipperino/releases/latest/download/latest.json`.
  - Add `%USERPROFILE%\.tauri\clipperino.key` as GitHub Actions secret `TAURI_SIGNING_PRIVATE_KEY` (and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if set).
  - Push repository to GitHub (`klyde1101/Clipperino`), add Dark & Light mode screenshots to `README.md`, and push tag `v0.1.1` to trigger `.github/workflows/release.yml` (which builds signed `.msi`, NSIS `.exe`, `.sig`, and `latest.json`).
- [x] **Expanded Unit & Integration Tests**:
  - Added Rust unit & security tests covering `analyzer.rs` JSON format parsing, DASH pairing (`mp4`/`webm`/`mkv`), livestream/playlist rejection, conditional `--js-runtimes node`, cookie-gated `--sleep-requests 1`, `downloader.rs` weighted DASH progress, disk preflight, bounded line reader, stale staging sweep, streaming SHA-256, and `cookie_args` validation (`40` Rust tests passing).
  - Added frontend unit tests for `formatters.ts`, `shortcuts.ts`, and `themes.ts` (`9` frontend tests passing via `pnpm test` glob).
- [ ] **Batch / Playlist Support**:
  - Optional playlist/multi-URL queue toggle and custom filename template setting.

---

## 4. Verification Log

| Date (Local) | Command / Check | Result |
|---|---|---|
| 2026-12-11 06:03 | `yt-dlp-x86_64-pc-windows-msvc.exe --version` | PASS (`2026.12.06`) |
| 2026-12-11 06:03 | `ffmpeg-x86_64-pc-windows-msvc.exe -version` | PASS (`N-129786-g3166f4523b-20261210`) |
| 2026-12-11 06:04 | `pnpm run build` (`tsc && vite build`) | PASS (0 errors, 4.13s) |
| 2026-12-11 07:02 | `cargo test --manifest-path src-tauri/Cargo.toml` | PASS (2/2 unit tests passed, 0 warnings) |
| 2026-12-11 07:10 | `pnpm tauri build` (`v0.1.0`) | PASS (0 warnings, `.msi` 91.55 MiB, NSIS `.exe` 72.92 MiB) |
| 2026-12-11 07:47 | `yt-dlp -4 --socket-timeout 15 --js-runtimes node` live test | PASS (4.3s vs indefinite IPv6 hang without `-4`) |
| 2026-12-11 07:49 | `pnpm run build` + `cargo test` (post-analysis hang fix) | PASS (0 errors, 0 warnings, 2/2 tests passed) |
| 2026-12-11 11:39 | Live End-to-End Runtime QA | PASS (verified by user) |
| 2026-12-11 12:09 | `.\scripts\fetch-sidecars.ps1` + `pnpm run build` + `cargo test` (`v0.1.1`) | PASS (0 errors, 0 warnings, 4/4 Rust tests passed) |
| 2026-12-11 12:13 | `pnpm tauri build` (`v0.1.1`) | PASS (0 warnings, built `clipperino.exe`, `Clipperino_0.1.1_x64_en-US.msi` [91.59 MiB], `Clipperino_0.1.1_x64-setup.exe` [72.95 MiB]) |
| 2026-12-11 12:26 | `pnpm run build` + `cargo test` (theme engine, speed slider, font scale) | PASS (0 errors, 0 warnings, 5/5 Rust tests passed) |
| 2026-12-11 12:30 | `pnpm tauri build` (`v0.1.1` rebuilt) | PASS (0 warnings, built `clipperino.exe`, `Clipperino_0.1.1_x64_en-US.msi` [91.67 MiB], `Clipperino_0.1.1_x64-setup.exe` [72.96 MiB]) |
| 2026-12-11 12:40 | `pnpm run build` + `cargo test` (queue upgrades, yt-dlp updater, custom shortcuts, Tauri updater plugin) | PASS (0 errors, 0 warnings, 5/5 Rust tests passed) |
| 2026-12-11 12:50 | `pnpm run build` + `cargo test` (security audit fixes & regression tests) | PASS (0 errors, 0 warnings, 14/14 Rust tests passed) |
| 2026-12-11 13:15 | `cargo test --lib` + `pnpm test` + `pnpm run build` (full security & edge-case suite) | PASS (27/27 Rust tests, 3/3 frontend tests, 0 errors, 0 warnings) |
| 2026-12-11 20:11 | `cargo test --lib` + `cargo check` + `pnpm test` + `pnpm run build` (review fixes + resource/timeout/cleanup upgrades) | PASS (38/38 Rust tests, 9/9 frontend tests, 0 errors, 0 warnings) |
| 2026-12-11 20:18 | `cargo test --lib` + `cargo check` + `pnpm test` + `pnpm run build` (security re-verification patches) | PASS (40/40 Rust tests, 9/9 frontend tests, 0 errors, 0 warnings) |
| 2026-12-11 21:35 | `cargo test --lib` + `cargo check` + `pnpm test` (glob) + `fetch-sidecars.ps1` syntax check (pre-commit audit fixes & doc sync) | PASS (40/40 Rust tests, 9/9 frontend tests, 0 errors, 0 warnings) |
| 2026-12-12 02:14 | `pnpm test` + `pnpm run build` + `cargo test --lib` + `cargo check` (`v0.1.2` TikTok, X, jav.guru & 18+ platform expansion) | PASS (44/44 Rust tests, 9/9 frontend tests, 0 errors, 0 warnings) |
| 2026-12-12 05:10 | 5-phase pre-commit audit: `javguru.rs` bounded stream + redirect/DNS hardening, Archify v0.1.2 diagrams, full doc sync, `.gitignore` hygiene, `pnpm test` + `cargo test --lib` | PASS (44/44 Rust tests, 9/9 frontend tests, 0 errors, 0 warnings) |

---

## 5. Changelog

### `2026-12-12` — `v0.1.2` Platform Expansion (TikTok, X, jav.guru, Sulasok TV & 18+ Sites)
- **Custom `jav.guru` & Sulasok TV Embed Resolver (`src-tauri/src/javguru.rs`)**: Added pure-Rust embed resolver fetching pages via pinned `System32\curl.exe` (`--proto =https --proto-redir =https --max-filesize 4194304 --max-time 20 -4`), filtering ad/widget iframes (`creative.`, `/widgets/`, `smartpop`, `campaignid=`), following internal `jav.guru` stream bridge tabs (Stream VO / LU / SB) and extracting `.m3u8` / `.mp4` / base64 `iframe_url` / `<iframe src>` candidates, failing cleanly on Cloudflare/CAPTCHA anti-bot gates, enforcing `validate_resolved_embed_url` + async DNS-public `verify_embed_host_is_public`, and auto-trying up to 5 ranked stream candidates until `yt-dlp` succeeds.
- **Native 9-Platform Expansion (`analyzer.rs`, `downloader.rs`, `models.rs`, `formatters.ts`)**: Added single-VOD validation, brand colors/badges, and clipboard auto-detect for **TikTok**, **X (Twitter)**, **jav.guru**, **Sulasok TV** (`sulasok.mom` / `sulasokvid.icu` / `sulasok.tv`), **PornHub**, **XVideos**, **XHamster**, **SpankBang**, and **Eporner**; threaded optional `--referer` through `MediaAnalysis`, `DownloadSelectionItem`, `analyzer.rs`, and `downloader.rs` (`validate_download_item_url`).
- **Version & Tests**: Bumped app version to `0.1.2` (`package.json`, `Cargo.toml`, `tauri.conf.json`, `App.tsx`) and expanded test suite to `53/53` passing (`44` Rust + `9` frontend).

### `2026-12-11` — `v0.1.1-beta.1` GitHub Release & Portable Packaging
- Added `scripts/package-portable.ps1` (`.zip` + `.7z` portable archives) and updated `.github/workflows/release.yml` for SHA-256 git clone, automatic unsigned fallback when `TAURI_SIGNING_PRIVATE_KEY` is unset, and automated prerelease publication (`v0.1.1-beta.1`).

### `2026-12-11` — TopBar GitHub Repository Button
- Added a Swiss-styled GitHub icon button beside the cookie status button in `src/components/TopBar.tsx` that opens `https://github.com/klyde1101/Clipperino` via `@tauri-apps/plugin-opener` (`openUrl`, with browser fallback). Verified with `pnpm run build` (0 errors).

### `2026-12-11` — Pre-Commit Audit Fixes, Sidecar Bootstrap Hardening & Full Doc Sync
- **Hardened `scripts/fetch-sidecars.ps1`**: Switched to `%SystemRoot%\System32\curl.exe`, pinned `--proto =https --proto-redir =https` and explicit `--max-filesize` caps, staged downloads inside `src-tauri/binaries/` (never `%TEMP%`), and enforced SHA-256 verification against pinned `yt-dlp` `SHA2-256SUMS` and BtbN FFmpeg `checksums.sha256` before executing or installing.
- **Refined `yt-dlp` Flags (`sidecar.rs`, `analyzer.rs`, `downloader.rs`)**:
  - Only pass `--sleep-requests 1` when `cookie_args(settings)` is actually non-empty (skipping delay when `CookieMode::File` has an empty/missing path).
  - Added cached `has_node_runtime()` detection in `sidecar.rs` so `--js-runtimes node` is only passed when `node` is present on `PATH`.
- **Updater Endpoint (`src-tauri/tauri.conf.json`)**: Updated `plugins.updater.endpoints` from `OWNER/Clipperino` to `https://github.com/klyde1101/clipperino/releases/latest/download/latest.json`.
- **Test Glob (`package.json`)**: Updated `pnpm test` to `node --test "src/**/*.test.ts"` so newly added frontend tests run automatically.
- **Full Documentation Sync**: Created `SECURITY.md` and synced `README.md`, `AGENTS.md`, `CONTRIBUTING.md`, and `PROGRESS.md` against `src-tauri/src/`.

### `2026-12-11` — Security Re-Verification Patches & Regression Tests (`49/49` Tests Passing)
- **External `yt-dlp.conf` Isolation (`analyzer.rs`, `downloader.rs`)**: Added `--ignore-config` to both `build_analyze_args` and `build_download_args` (plus `--playlist-items 1` to `build_download_args`) so local/user `yt-dlp.conf` files can never inject `--exec` or `--recode-video`.
- **Eliminated `%TEMP%` Updater TOCTOU & Added `curl` Size Caps (`sidecar.rs`)**: `update_yt_dlp_sidecar` now downloads directly into the bundled sidecar's private directory (`yt-dlp-new-<uuid>.exe`), hashes and self-checks in-place before atomic rollback-safe rename, and pins `--max-filesize` (`1 MiB` for API/`SHA2-256SUMS`, `100 MiB` for binary).
- **Server-Validated Host Pacing & Cumulative DASH Size Cap (`downloader.rs`)**: Moved `validate_media_url` ahead of per-host semaphore acquisition so `host_limiters` keys strictly on the validated `&'static str` platform (preventing IPC `item.platform` bypass/map growth), and summed downloaded bytes across two-leg DASH streams for live `maxFileSizeGb` enforcement.
- **URL Validation & Cooldown Hardening (`analyzer.rs`, `lib.rs`, `formatters.ts`)**: Upgraded `http://` -> `https://`, rejected non-standard ports (`!= 80/443`), blocked YouTube `/results`/`/hashtag`/`/live` and Facebook/Instagram profile pages, aligned frontend Twitch VOD/clip matching + credential/port checks, and validated URLs before consuming the `2s` `analyze_url` cooldown.
- Added 2 Rust security regression tests (`40` Rust tests) and expanded `formatters.test.ts` (`9` frontend tests).

### `2026-12-11` — Code Review Fixes + Resource, Timeout & Cleanup Lifecycle Upgrades (`47/47` Tests Passing)
- **Memory-Safe Streaming & Non-Blocking Sidecar Staging (`sidecar.rs`, `analyzer.rs`, `downloader.rs`)**:
  - Replaced whole-file `std::fs::read` in `sha256_file_hex` with 64 KiB streaming reads (`BufReader` + `Sha256::update`) plus `sha256_file_hex_async` on Tokio's blocking pool; cached dev `ffmpeg.exe` shim per session under `app_local_data_dir()/ffmpeg-shim/<hash12>/` with no `%TEMP%` fallback.
  - Replaced unbounded `child.wait_with_output()` in `analyzer.rs` with capped async streaming (`16 MiB` stdout / `256 KiB` stderr) and replaced unbounded `BufReader::lines()` in `downloader.rs` with 64 KiB `read_bounded_line` + 12-line `VecDeque` ring buffer for stderr.
- **Playlist/Livestream Guards & Rate-Limit Protection (`analyzer.rs`, `downloader.rs`, `lib.rs`, `SettingsDrawer.tsx`)**:
  - Rejected pure playlist/channel URLs (`youtube.com/playlist`, `/@handle`, `/channel/`, bare `twitch.tv/<channel>`) and active livestreams / upcoming premieres (`is_live`, `is_upcoming`), while allowing finished `was_live`/`post_live` VODs and keeping `--playlist-items 1` as a backend safety net.
  - Added `2s` `analyze_url` cooldown in `lib.rs`, `SAFE HOST PACING (MAX 3/SITE)` setting (`safeHostPacing`, default ON, includes subtitles) in `downloader.rs` & Settings, automatic `--sleep-requests 1` when cookies are active, and explicit `HTTP 429` cooldown hints.
- **Disk Preflight, Size Caps, Hidden Staging & Watchdogs (`downloader.rs`, `models.rs`, `SettingsDrawer.tsx`)**:
  - Moved per-task temp staging into hidden `<output_dir>/.clipperino-tmp/job-<uuid>/` (Windows `FILE_ATTRIBUTE_HIDDEN`, auto-removed when empty) with 5-attempt exponential backoff deletion (~3s) and background startup sweep of stale `job-*` dirs.
  - Added Windows `GetDiskFreeSpaceExW` free-space preflight (`>= 2× estimatedBytes + 512 MiB`, or `>= 1 GiB` when unknown) and configurable `MAX FILE SIZE CAP` (`maxFileSizeGb`, default `8 GB`, `0` = unlimited) enforced via `--max-filesize` + live `downloaded_bytes` kill-switch.
  - Added `90s` zero-progress download stall watchdog and `10 min` remux ceiling timeout, failing cleanly to `error` with 1-click Retry.
- **Correctness, Atomic Writes, Exit Lifecycle & Frontend Polish (`downloader.rs`, `settings.rs`, `sidecar.rs`, `lib.rs`, `App.tsx`, `shortcuts.ts`)**:
  - Added `retry_task` status guard (`error`/`cancelled` only) + upfront format/sub validation, `cancel_task` UUID/existence check + history persistence, `history_lock`-serialized atomic `history.json` writes, atomic `settings.json` writes, sibling-temp atomic cross-drive `finalize_output_file` with partial cleanup, propagated `next_entry()` errors, HTTPS-only `curl.exe` redirects (`--proto =https --proto-redir =https`), bundled-consistent rollback-safe `update_yt_dlp_sidecar`, and `cookie_args` path/existence validation.
  - Added active-download window close confirmation modal (`Cancel & Exit` vs `Keep Downloading`), `has_active_downloads` / `shutdown_active_tasks` IPC commands, `RunEvent::Exit` synchronous PID-kill fallback, editable-input shortcut guard (`hasPrimaryModifier`/`isEditableTarget`), dynamic app version (`getVersion()`), and surfaced IPC errors in `App.tsx`.
- **Expanded Tests (`47/47` passing)**: Added 11 new Rust tests (`38` total) and 6 new frontend tests (`shortcuts.test.ts`, `themes.test.ts` -> `9` total via `pnpm test`).

### `2026-12-11` — Automated Security & Edge-Case Test Suites (`30/30` Passing)
- Extracted pure subprocess argument builders `build_analyze_args` (`analyzer.rs`), `build_download_args` (`downloader.rs`), and `cookie_args` (`settings.rs`) to test exact `yt-dlp` argv vectors without spawning external network processes.
- Added `src-tauri/src/security_tests.rs` (13 new Rust tests -> `27` total) testing command injection payloads (`; ls`, `$(whoami)`, backticks, `--exec`, `--config-locations`, newlines), SSRF inputs (`127.0.0.1`, `169.254.169.254`, RFC1918, `file:///etc/passwd`, authority/subdomain spoofing), path traversal (`../../`, `history.json`, executable extensions, end-to-end `finalize_output_file`), invalid/unsupported domains, System32/SHA-256 sidecar checks, and `ConcurrencyLimiter` resizing.
- Fixed edge-case bug caught by tests: `sanitize_filename` now collapses `..` sequences (handling both ellipses `...` in real video titles and stripped `../../` payloads) so `ensure_contained_dest` stays safe without false rejections.
- Added `src/lib/formatters.test.ts` (`pnpm test`, `3/3` passing via `node --test`) and wired `pnpm test` into `.github/workflows/release.yml`.

### `2026-12-11` — Security Audit Hardening & Regression Tests (`14/14` Passing)
- **CLI Option Injection & SSRF (`src-tauri/src/analyzer.rs`, `src-tauri/src/downloader.rs`)**:
  - Added `validate_media_url` enforcing `http`/`https` schemes, rejecting leading `-`, control chars, embedded credentials, loopback/private/non-allowlisted hosts (restricting to YouTube, Twitch, Facebook, Instagram), and validating remote `webpage_url` before reuse.
  - Added `validate_thumbnail_url` requiring HTTPS and rejecting localhost/RFC1918/link-local IPs.
  - Added `--` end-of-options separator before all `yt-dlp` URLs and allowlist validators `validate_format_id` and `validate_sub_lang`.
- **Path Traversal & Arbitrary File Write (`src-tauri/src/downloader.rs`)**:
  - Added `sanitize_media_extension` enforcing a safe media/subtitle allowlist (blocking `.exe`, `.bat`, `.ps1`, `.lnk`, and traversal paths) plus `ensure_contained_dest` verifying finalized outputs remain inside `output_dir`.
  - Validated `history.json` and retry `task_id` values as UUIDs before constructing `job-<id>` temp paths.
  - Moved dev `ffmpeg` shim from shared `%TEMP%` into `app_local_data_dir()` and upgraded comparison from byte length to SHA-256 (`sha2`).
- **System Binary Planting & Sidecar Update Integrity (`src-tauri/src/sidecar.rs`)**:
  - Resolved `taskkill.exe` and `curl.exe` explicitly from `%SystemRoot%\System32`.
  - Added `resolve_bundled_sidecar_path` so `update_yt_dlp_sidecar` never overwrites external `PATH` binaries, and enforced SHA-256 verification against GitHub's pinned `SHA2-256SUMS` before executing or installing downloaded `yt-dlp.exe`.
- **WebView2 CSP (`src-tauri/tauri.conf.json`)**:
  - Replaced `"csp": null` with a strict Content Security Policy.
- Added 9 security regression unit tests (`14/14` Rust tests passing, 0 warnings).

### `2026-12-11` — Queue Upgrades, In-App `yt-dlp` Updater, Custom Shortcuts & Tauri Auto-Updater
- **Queue Upgrades (`downloader.rs`, `TransferQueue.tsx`, `lib.rs`)**:
  - Added weighted two-leg DASH progress smoothing (video leg `0–82%`, audio leg `82–98%`, `[Merger]` `99%`, `completed` `100%`) so progress never resets backward.
  - Added `retry_download` IPC command and Retry button (`RotateCcw`) for errored/cancelled tasks without re-analyzing the URL.
  - Added persistent download history (`<app_config_dir>/history.json`, up to 100 entries) loaded on startup and cleared on `clear_finished_downloads`.
- **In-App `yt-dlp` Updater (`sidecar.rs`, `lib.rs`, `SettingsDrawer.tsx`)**:
  - Added `check_yt_dlp_latest` and `update_yt_dlp` commands using hidden `curl.exe` (`CREATE_NO_WINDOW`) to query GitHub Releases, verify `--version`, and swap the sidecar binary cleanly.
- **Customizable Keyboard Shortcuts (`shortcuts.ts`, `models.rs`, `SettingsDrawer.tsx`, `App.tsx`)**:
  - Added persistent customizable shortcuts (`openSettings`, `toggleTheme`, `focusUrl`, `pasteAndAnalyze`, `startDownload`, plus `Escape`) with interactive key-combo recording and Reset button in Settings.
- **App Auto-Update & Manual Update (`tauri-plugin-updater`, `tauri-plugin-process`)**:
  - Installed `@tauri-apps/plugin-updater`, `@tauri-apps/plugin-process`, `tauri-plugin-updater`, and `tauri-plugin-process`; generated Minisign keypair (`~/.tauri/clipperino.key`) and enabled `createUpdaterArtifacts: true` in `tauri.conf.json` + signing env vars in `.github/workflows/release.yml`.
  - Added `autoCheckUpdates` (startup auto-check), `autoInstallUpdates` (automatic download/install/relaunch), manual `CHECK FOR UPDATES` & `INSTALL` controls in Settings, and a dismissible update banner in `App.tsx`.
- Verified with `pnpm run build` (0 errors) and `cargo test` (`5/5` passed, 0 warnings).

### `2026-12-11` — Font Scaling, Color Theme Presets + Custom Picker & Speed Slider (`v0.1.1`)
- Scaled typography globally by increasing root font size (`html { font-size: 17.5px }`) and converting fixed `9px`–`11px` micro-labels to proportional `rem` units across all components.
- Added persistent color theme customization (`colorPreset`, `customAccent`, `customCanvas`, `customSurface` in `models.rs`/`settings.rs`/`types.ts`) with `src/lib/themes.ts` providing 6 Swiss presets (`VERMILION`, `COBALT`, `EMERALD`, `AMBER`, `VIOLET`, `MONO`), custom Accent/Canvas/Surface color pickers with reset, and luminance-based `--accent-fg` auto-contrast.
- Replaced the custom speed-limit text input in `SettingsDrawer.tsx` with a 20-stop Swiss range slider (`100 KB/s`–`100 MB/s` + `UNLIMITED`) synced bidirectionally with all preset buttons.
- Added Rust unit test `sanitizes_hex_colors` (`5/5` Rust tests passing) and rebuilt `v0.1.1` Windows `.exe`, `.msi`, and NSIS installers.

### `2026-12-11` — `v0.1.1` UI Polish, Speed Limit, Twitch Support & Open-Source Release Files
- Marked live QA complete.
- Updated platform labels to match brand colors: YouTube (`#FF0000`), Twitch (`#9146FF`), Facebook (`#1877F2`), and Instagram (`#E1306C`), and added Twitch URL detection in `src-tauri/src/analyzer.rs` and `src/lib/formatters.ts`.
- Simplified `src/components/TopBar.tsx`: removed `NO-REENCODE ENGINE`, `YT-DLP + FFMPEG` pill, CPU icon, and active/max concurrency counter; renamed theme toggle labels from `PAPER`/`CARBON` to `LIGHT`/`DARK`.
- Added per-task download speed limit (`speedLimit` setting in `models.rs`/`settings.rs`/`types.ts`, `--limit-rate` flag in `downloader.rs`, preset buttons + custom input in `SettingsDrawer.tsx`).
- Generated open-source GitHub files: canonical GPL-3.0 `LICENSE`, `scripts/fetch-sidecars.ps1`, `.github/workflows/release.yml`, and `CONTRIBUTING.md`.
- Added Rust unit tests for `sanitize_speed_limit` and `detect_platform` (`4/4` passing).
- Bumped version to `0.1.1` across `package.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json`, and rebuilt Windows release `.exe`, `.msi`, and NSIS installers.

### `2026-12-11` — Fix Indefinite `ANALYZING` Hang & Focus Race
- Diagnosed root cause: `yt-dlp` hung indefinitely on `Downloading webpage` over broken/blackholed IPv6 routes on Windows, and simultaneous DOM `focus` + Tauri `onFocusChanged` events spawned duplicate `yt-dlp` instances.
- Added `-4` (`--force-ipv4`), `--socket-timeout 15`, `--js-runtimes node` (enables YouTube EJS challenge solving via installed Node.js), and `Stdio::null()` stdin to both `src-tauri/src/analyzer.rs` and `src-tauri/src/downloader.rs`.
- Added 45-second timeout and process-tree termination on timeout/re-analyze in `src-tauri/src/analyzer.rs`, plus `cancel_analysis` Tauri IPC command in `src-tauri/src/lib.rs`.
- Fixed synchronous `analyzingRef` lock, 500ms focus-check debounce, stale-request guarding, and clickable `CANCEL` button during analysis in `src/App.tsx`.
- Verified with `pnpm run build` and `cargo test` (0 warnings, 2/2 tests passing).

### `2026-12-11` — Initial MVP Build & Release Packaging (`v0.1.0`)
- Scaffolded Tauri v2 + React 19 + TypeScript 5.8 + Tailwind CSS v4 project in `c:\xampp\htdocs\Clipperino`.
- Installed Rustup (`1.100.1`), VS 2022 Build Tools (`MSVC 14.44.35207` + Windows SDK `10.0.26100.0`), and bundled `yt-dlp` + `ffmpeg` Windows x64 sidecars.
- Implemented complete Rust backend (`models.rs`, `sidecar.rs`, `settings.rs`, `analyzer.rs`, `downloader.rs`, `lib.rs`) enforcing strict no-reencode policy, Tokio Semaphore concurrency (1–8), isolated per-task temp dirs, collision-free filenames, hidden Windows processes, and process-tree cancellation.
- Implemented Swiss Style frontend (`TopBar`, `FormatMatrix`, `TransferQueue`, `SettingsDrawer`, `App`) with Dark Mode default, 1-click Light Mode toggle, bundled IBM Plex Sans/Mono, and window-focus clipboard auto-detect.
- Updated `tauri.conf.json` bundle identifier to `com.clipperino.desktop` to eliminate macOS `.app` suffix warning.
- Verified `cargo test`, `pnpm run build`, and full `pnpm tauri build` producing Windows `.exe`, `.msi`, and NSIS installers.
- Added cross-tool synchronization docs (`AGENTS.md`, `PROGRESS.md`, `README.md`).
