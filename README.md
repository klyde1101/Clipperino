# CLIPPERINO

Latest Version Download:
https://github.com/klyde1101/Clipperino/releases/tag/v0.1.2-beta.1

Windows desktop lossless media downloader for **YouTube, Twitch, Facebook, Instagram, TikTok, X, and 18+ adult websites**. Built with **Tauri v2** (Rust + WebView2 + React + TypeScript + Tailwind CSS v4) and bundled `yt-dlp.exe` + `ffmpeg.exe` sidecars.

## Features

- **Supported Platforms**: YouTube, Twitch, Facebook, Instagram, TikTok, X, and 18+ adult websites (clipboard auto-detect on window focus or paste).
- **Lossless Multi-Select**:
  - `01 VIDEO` — Progressive downloads directly; DASH 720p–4K remuxed via stream copy (`ffmpeg -c copy`, no re-encoding).
  - `02 AUDIO ONLY` — Raw `.m4a` / `.webm` audio streams.
  - `03 SUBTITLES` — Raw `.vtt` / `.srt` manual and auto-generated captions.
- **Single-VOD & Safety Guards**: HTTPS-only (ports 80/443), rejects playlists/channels/search/profile pages and active livestreams (`is_live` / `is_upcoming`), allows finished VODs (`was_live` / `post_live`), `2s` analysis cooldown, and clean failure on anti-bot/CAPTCHA pages.
- **Concurrency & Resource Limits**:
  - Global Tokio `Semaphore` (`1–8`, default `4`) + **Safe Host Pacing** (max `3` concurrent tasks per site, including subtitles; auto `--sleep-requests 1` when cookies are active).
  - Speed limit slider & presets (`--limit-rate`), configurable **Max File Size Cap** (default `8 GB`, `0` = unlimited, up to `256 GB`), and disk-space preflight (`>= 2× size + 512 MiB`, or `1 GiB` if unknown).
  - Hidden same-drive staging (`<output_dir>/.clipperino-tmp/job-<id>/`), `90s` stall watchdog, `10 min` remux ceiling, atomic collision-free filenames, and full Windows process-tree cancellation (`taskkill /F /T`).
- **Cookies, Updaters & UI**: Browser cookies (`Firefox`, `Edge`, `Chrome`, `Brave`) or `cookies.txt`, SHA-256-verified in-app `yt-dlp` updater, Minisign-signed app updater, customizable shortcuts, Dark/Light mode, and 6 Swiss color presets + custom color picker.

## Sidecars & Runtime

- **Sidecars**: Bundled in Windows releases. Locally, run `.\scripts\fetch-sidecars.ps1` (HTTPS + SHA-256 verified). Falls back to `PATH` for read-only invocation if not bundled.
- **Node.js (Optional)**: If `node.exe` is on `PATH`, `--js-runtimes node` is passed automatically for YouTube EJS challenges; omitted cleanly otherwise.

## Quick Start (Windows PowerShell)

```powershell
pnpm install
.\scripts\fetch-sidecars.ps1
pnpm tauri dev
```

### Test & Build

```powershell
# Frontend tests + build
pnpm test
pnpm run build

# Rust tests + check
cargo test --manifest-path src-tauri/Cargo.toml --lib
cargo check --manifest-path src-tauri/Cargo.toml

# Local unsigned installers (no signing key needed)
pnpm tauri build --config '{"bundle":{"createUpdaterArtifacts":false}}'

# Signed release build (required when createUpdaterArtifacts is true)
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content "$env:USERPROFILE\.tauri\clipperino.key" -Raw
pnpm tauri build

# Portable .zip / .7z archive
.\scripts\package-portable.ps1
```

## Docs & License

- [`AGENTS.md`](./AGENTS.md) — Architecture, security constraints & IPC contract
- [`SECURITY.md`](./SECURITY.md) — Vulnerability reporting & trust boundaries
- [`CONTRIBUTING.md`](./CONTRIBUTING.md) — Setup & PR checklist
- [`PROGRESS.md`](./PROGRESS.md) — Status, verification log & changelog
- [`LICENSE`](./LICENSE) — **GPL-3.0** (matching bundled BtbN GPL `ffmpeg.exe`)
