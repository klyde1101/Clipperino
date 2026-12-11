# AGENTS.md — Clipperino AI & Developer Guide

> **Sync Rule for All AI Tools & Contributors**: After every meaningful code, configuration, or architecture change, update [`PROGRESS.md`](./PROGRESS.md) (changelog, completed milestones, verification results, and remaining tasks) and keep this file and [`README.md`](./README.md) in sync so every tool and collaborator shares accurate context.

---

## 1. Project Overview

**Clipperino** is a Windows desktop multi-format lossless media downloader for **YouTube, Twitch, Facebook, Instagram, TikTok, X, jav.guru, Sulasok TV, PornHub, XVideos, XHamster, SpankBang, and Eporner** (licensed under GPL-3.0).

- **Workspace**: `c:\xampp\htdocs\Clipperino`
- **Desktop Framework**: Tauri v2 (`tauri` 2.x, WebView2, Rust 2021 edition)
- **Frontend**: React 19 + TypeScript 5.8 + Vite 6 + Tailwind CSS v4 (`@tailwindcss/vite`)
- **Fonts**: Bundled offline via `@fontsource/ibm-plex-sans` and `@fontsource/ibm-plex-mono`
- **Sidecar Binaries** (`src-tauri/binaries/`, bundled via `externalBin`):
  - `yt-dlp-x86_64-pc-windows-msvc.exe`
  - `ffmpeg-x86_64-pc-windows-msvc.exe`

---

## 2. Repository Map

```text
Clipperino/
├── AGENTS.md                        # Cross-tool AI instructions & architecture contract
├── PROGRESS.md                      # Live status, changelog, verification log, remaining tasks
├── README.md                        # Quick-start overview and usage commands
├── CONTRIBUTING.md                  # Contributor setup, rules, and PR checklist
├── SECURITY.md                      # Security policy, threat boundaries, and integrity guarantees
├── LICENSE                          # GNU General Public License v3.0 (GPL-3.0)
├── .github/workflows/release.yml    # GitHub Actions Windows release & installer pipeline
├── scripts/
│   ├── fetch-sidecars.ps1           # Downloads yt-dlp & BtbN FFmpeg GPL sidecars
│   └── package-portable.ps1         # Packages portable .zip & .7z Windows archives
├── package.json                     # Frontend & Tauri CLI scripts (pnpm)
├── vite.config.ts                   # Vite + React + Tailwind CSS v4 config (port 1420)
├── index.html                       # Root HTML shell (defaults to class="dark")
├── src/
│   ├── main.tsx                     # Fontsource imports + React mount
│   ├── index.css                    # Tailwind v4 + Dark & Light CSS variables
│   ├── types.ts                     # TypeScript types mirroring src-tauri/src/models.rs
│   ├── App.tsx                      # Main state, clipboard auto-detect, IPC wiring
│   ├── lib/
│   │   ├── formatters.ts            # URL detection, platform brand colors, formatters
│   │   ├── formatters.test.ts       # Frontend security & URL edge-case tests (`pnpm test`)
│   │   ├── themes.ts                # 6 Swiss color presets + custom hex palette & auto-contrast
│   │   ├── themes.test.ts           # Frontend theme preset & contrast tests (`pnpm test`)
│   │   ├── shortcuts.ts             # Customizable keyboard shortcut parser, matcher & input guards
│   │   └── shortcuts.test.ts        # Frontend shortcut & editable-target guard tests (`pnpm test`)
│   └── components/
│       ├── TopBar.tsx               # Minimalist 48px Swiss bar + 1-click Light/Dark toggle
│       ├── FormatMatrix.tsx         # 3-column Swiss multi-select (01 Video, 02 Audio, 03 Subs)
│       ├── TransferQueue.tsx        # Real-time transfer telemetry, cancel, open/reveal
│       └── SettingsDrawer.tsx       # Output dir, concurrency 1–8, speed slider, color themes, cookies, clipboard, sidecars
└── src-tauri/
    ├── Cargo.toml                   # Rust crates (tauri v2, tokio, serde, uuid, url, sha2, dialog/opener/clipboard/updater/process plugins)
    ├── tauri.conf.json              # Window config, externalBin sidecars, bundle icons, signed updater config
    ├── capabilities/default.json    # Tauri v2 permissions (dialog, opener, clipboard-manager, updater:default, process:allow-restart, core:window:allow-destroy)
    ├── binaries/                    # Sidecar executables (ignored by git)
    ├── icons/                       # App icons generated via `pnpm exec tauri icon`
    └── src/
        ├── main.rs                  # Windows GUI entry (`windows_subsystem = "windows"`)
        ├── lib.rs                   # Tauri builder, AppState, 16 invoke commands, RunEvent::Exit cleanup
        ├── models.rs                # Shared serde camelCase structs
        ├── sidecar.rs               # Sidecar resolution, CREATE_NO_WINDOW, taskkill tree
        ├── settings.rs              # Persistent settings.json + yt-dlp cookie arg builder
        ├── analyzer.rs              # yt-dlp JSON format parser -> 3 categorized columns
        ├── javguru.rs               # jav.guru & Sulasok TV embed/Vidara resolver (bounded curl.exe HTTPS, DNS-public SSRF guard, anti-bot fail-fast)
        ├── downloader.rs            # Tokio Semaphore engine, isolated temp dirs, remux -c copy
        └── security_tests.rs        # Automated SSRF, command injection & path traversal tests
```

---

## 3. Non-Negotiable Technical Constraints

1. **Strict No-Reencode Policy**:
   - **01 Video (Progressive)**: Downloaded directly via `-f <format_id>`. No ffmpeg processing.
   - **01 Video (DASH 720p–4K video-only)**: Paired in `analyzer.rs` with the best compatible native audio track (`mp4`+`m4a` -> `.mp4`, `webm`+`webm` -> `.webm`, fallback -> `.mkv`) and merged strictly with `--merge-output-format <ext> --postprocessor-args "Merger+ffmpeg:-c copy"`. **Never** pass `--recode-video`.
   - **02 Audio Only**: Downloaded raw via `-f <format_id>` as native `.m4a` / `.webm`. **Never** pass `-x`, `--extract-audio`, or `--audio-format`.
   - **03 Subtitles**: Downloaded raw via `--skip-download` + `--write-subs` (manual) or `--write-auto-subs` (auto) + `--sub-langs <lang>` + `--sub-format <vtt|srt>/best`.
2. **Concurrency, Resource Limits, Watchdogs & Isolation**:
   - Controlled by a dynamically resizable global **Tokio `Semaphore`** (`ConcurrencyLimiter` in `src-tauri/src/downloader.rs`), default `4`, range `1–8`, plus **Safe Host Pacing** (`safeHostPacing`, default `true`) capping per-platform concurrency at `3` (including subtitles) and automatically adding `--sleep-requests 1` when cookies are actually configured and passed.
   - Optional per-task download speed limit (`speedLimit` in `AppSettings`, sanitized in `settings.rs`) passed via `yt-dlp --limit-rate <rate>` (blank = unlimited), and configurable **Max File Size Cap** (`maxFileSizeGb`, default `8 GB`, `0` = unlimited, UI presets `2/4/8/16/32 GB / MAX`, backend clamped `0..=256`) enforced both via `--max-filesize` and live cumulative DASH `downloaded_bytes` monitoring.
   - Pure playlist/channel/search/profile URLs and active livestreams / upcoming premieres (`is_live`, `is_upcoming`) are rejected; completed VODs (`was_live`, `post_live`) are allowed, with `--no-playlist --playlist-items 1`, `2s` `analyze_url` cooldown, and `16 MiB` stdout cap in `analyzer.rs`.
   - Preflight disk-space check requires `>= 2× estimatedBytes + 512 MiB` (or `>= 1 GiB` when size is unknown, minimum `512 MiB` floor) before spawning downloads.
   - Every task runs inside its own isolated staging directory inside `<output_dir>/.clipperino-tmp/job-<task_id>/` (Windows `HIDDEN` attribute, auto-removed when empty) passed to `-P temp:` and `-P home:`, preventing `.part` collisions and keeping remux + final placement on the same drive. Cleanup uses 5-attempt exponential backoff (~3s) plus a startup sweep of stale `job-*` folders.
   - Active downloads enforce a `90s` zero-progress stall watchdog and a `10 min` remux ceiling timeout, failing cleanly to `error` (with 1-click Retry). Closing the window with active downloads prompts before killing all process trees and sweeping temp dirs (`RunEvent::Exit` fallback kills any remaining PIDs).
   - Final filenames are sanitized for Windows and allocated under `filename_lock` (`Title [Label].ext`, `Title [Label] (1).ext`, ...) with atomic sibling-temp fallback on cross-drive moves.
3. **Security Hardening, Hidden Processes & Process-Tree Cancellation**:
   - All Windows subprocesses (`yt-dlp`, `ffmpeg`, `taskkill.exe`, `curl.exe`) MUST set `.creation_flags(0x0800_0000)` (`CREATE_NO_WINDOW`). System executables (`taskkill.exe`, `curl.exe`) MUST resolve explicitly from `%SystemRoot%\System32` (`resolve_system32_binary`), and `curl.exe` MUST pin `--proto =https --proto-redir =https` with explicit `--max-filesize` caps.
   - All `yt-dlp` invocations MUST pass `--ignore-config`, `--no-playlist`, and `--playlist-items 1` (blocking external `yt-dlp.conf` flag injection and multi-item enumeration), and only pass `--js-runtimes node` when `node` is detected on `PATH` (`has_node_runtime`). All URLs MUST pass `validate_media_url` (`https` upgrade, standard ports only, 13-platform allowlist: YouTube/Twitch/Facebook/Instagram/TikTok/X/jav.guru/Sulasok TV/PornHub/XVideos/XHamster/SpankBang/Eporner, no `-` prefix/credentials, no playlist/channel/search/profile/listing pages) and be preceded by `--`. Resolved `jav.guru` & `Sulasok TV` embeds (`src-tauri/src/javguru.rs`) MUST fetch pages via `System32\curl.exe` (`--proto =https --proto-redir =https --max-redirs 3` with bounded async caps: `4 MiB` HTML / `256 KiB` Vidara API JSON without redirects), fail cleanly on anti-bot/CAPTCHA pages (never bypass), validate both the platform `--referer` and resolved HTTPS embed URL (`validate_download_item_url` + `verify_embed_host_is_public` DNS-rebinding check pre-fetch and pre-download), and enforce `--referer`. `format_id` and `sub_lang` MUST pass allowlist validation (filtered during analysis and enforced before download/retry), and per-host pacing MUST key on the server-validated platform.
   - Sidecar resolution (`resolve_sidecar_path`) checks bundled app directories first and falls back to `PATH` for read-only invocation only; `update_yt_dlp_sidecar` strictly refuses non-bundled `PATH` binaries.
   - Finalized output extensions MUST pass `sanitize_media_extension` (media/subtitle allowlist only) and `ensure_contained_dest` (no traversal outside `output_dir`). `history.json`, `cancel_download`, and `retry_download` `task_id` values MUST be valid UUIDs; `settings.json` and `history.json` writes MUST be atomic (temp file + rename, serialized by lock for `history.json`).
   - `update_yt_dlp_sidecar` MUST download directly into the bundled sidecar's own directory (never `%TEMP%` to avoid TOCTOU), check version against and only replace bundled sidecars (`resolve_bundled_sidecar_path`), verify streaming 64 KiB SHA-256 against `SHA2-256SUMS`, and swap via rollback-safe atomic rename. `scripts/fetch-sidecars.ps1` enforces the same `System32\curl.exe` HTTPS-only + `--max-filesize` + SHA-256 verification rules.
   - Cancelling a running task MUST terminate its entire process tree via `taskkill.exe /F /T /PID <pid>` so child `ffmpeg.exe` processes never orphan, then remove its temp directory with bounded backoff retries.
   - Because Tauri dev mode keeps the target triple suffix (`ffmpeg-x86_64-pc-windows-msvc.exe`), `prepare_ffmpeg_dir_async` in `downloader.rs` stages a session-cached, streaming SHA-256-verified `ffmpeg.exe` shim inside `app_local_data_dir()/ffmpeg-shim/<hash12>/` (no `%TEMP%` fallback).
4. **Cookies Support**:
   - Modes: `none`, `browser` (`firefox` | `edge` | `chrome` | `brave` -> `--cookies-from-browser <browser>`), or `file` (Netscape `cookies.txt` -> `--cookies <path>`).
5. **Swiss Style Design System**:
   - Border radius strictly `0–2px`. Exposed `1px` hairlines.
   - Typography: Root `17.5px` base scale; `IBM Plex Sans` for labels/headings; `IBM Plex Mono` with `font-variant-numeric: tabular-nums` (`.font-mono-tabular`) for all metrics, resolutions, bitrates, sizes, percentages, speeds, ETAs, and counters.
   - **Color Themes (`src/lib/themes.ts`)**: Default Dark Mode (`#0E0E0E` / `#171717` / `#FF4522`) + 1-click Light Mode toggle, 6 Swiss color presets (`swiss-vermilion`, `zurich-cobalt`, `alpine-emerald`, `amber-signal`, `ultraviolet`, `monochrome`), plus a `custom` theme with Accent/Canvas/Surface color pickers and luminance-computed `--accent-fg` contrast.
   - **Platform Brand Labels**: YouTube `#FF0000`, Twitch `#9146FF`, Facebook `#1877F2`, Instagram `#E1306C`, TikTok `#FF0050`, X `#1D9BF0`, jav.guru `#E11D48`, Sulasok TV `#F43F5E`, PornHub `#FF9000`, XVideos `#DE2600`, XHamster `#E34449`, SpankBang `#FF6B00`, Eporner `#D61F3C`.

---

## 4. Tauri v2 IPC Contract

### Commands (`src-tauri/src/lib.rs`)
| Command | Input | Output | Purpose |
|---|---|---|---|
| `get_settings` | — | `AppSettings` | Load persisted app settings |
| `update_settings` | `newSettings: AppSettings` | `AppSettings` | Persist settings & live-update Tokio Semaphore limit |
| `get_sidecar_status` | — | `SidecarStatus` | Verify `yt-dlp` & `ffmpeg` paths and versions |
| `detect_supported_url` | `url: string` | `string \| null` | Platform classification (`youtube`/`twitch`/`facebook`/`instagram`/`tiktok`/`x`/`javguru`/`sulasok`/`pornhub`/`xvideos`/`xhamster`/`spankbang`/`eporner`) |
| `analyze_url` | `url: string` | `MediaAnalysis` | Run bounded `yt-dlp --ignore-config -4 --socket-timeout 15 --no-playlist --playlist-items 1 --dump-single-json` (resolving `jav.guru`/`Sulasok TV` embeds + `--referer` first when needed; plus `--js-runtimes node` if detected; 2s cooldown, 45s timeout, 16 MiB cap) and categorize formats |
| `cancel_analysis` | — | `void` | Terminate any active in-flight `yt-dlp` analysis process tree |
| `start_downloads` | `items: DownloadSelectionItem[]` | `DownloadTaskState[]` | Disk-preflight & enqueue simultaneous downloads onto per-host + global Tokio Semaphores |
| `get_download_tasks` | — | `DownloadTaskState[]` | List all queue tasks (newest first) |
| `cancel_download` | `taskId: string` | `void` | Cancel queued task or kill active process tree & persist history |
| `cancel_all_downloads` | — | `void` | Cancel all active/queued tasks |
| `clear_finished_downloads` | — | `DownloadTaskState[]` | Remove completed/cancelled/errored tasks & update `history.json` |
| `retry_download` | `taskId: string` | `DownloadTaskState` | Retry an errored/cancelled task using its saved selection (guarded against active/completed tasks) |
| `check_yt_dlp_latest` | — | `YtDlpUpdateInfo` | Compare local `yt-dlp` version against latest GitHub Release (HTTPS-only) |
| `update_yt_dlp` | — | `YtDlpUpdateInfo` | Download, streaming SHA-256 verify, and atomically swap bundled `yt-dlp` sidecar |
| `has_active_downloads` | — | `bool` | Check whether any queued/downloading/remuxing tasks are active |
| `shutdown_active_tasks` | — | `void` | Terminate active analysis & download process trees and sweep staging dirs before exit |

### Events
- `download-progress` -> Payload: `DownloadTaskState` (emitted on queue, progress tick, remuxing `-c copy`, completion, cancellation, or error).

---

## 5. Build, Test & Dev Commands (Windows PowerShell)

Ensure `%USERPROFILE%\.cargo\bin` is in `PATH`:

```powershell
# Frontend tests + typecheck + production bundle
pnpm test
pnpm run build

# Rust unit & security tests (`--lib` runs cleanly even while `pnpm tauri dev` is open)
cargo test --manifest-path src-tauri/Cargo.toml --lib
cargo check --manifest-path src-tauri/Cargo.toml

# Run desktop app in development mode
pnpm tauri dev

# Build signed production Windows executable & installers (requires TAURI_SIGNING_PRIVATE_KEY)
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content "$env:USERPROFILE\.tauri\clipperino.key" -Raw
pnpm tauri build

# Or build unsigned installers locally without updater signing artifacts
pnpm tauri build --config '{"bundle":{"createUpdaterArtifacts":false}}'
```
