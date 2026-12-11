# CLIPPERINO

Swiss-styled Windows desktop multi-format lossless media downloader for **YouTube, Twitch, Facebook, Instagram, TikTok, X, jav.guru, Sulasok TV (`sulasok.mom` / `sulasokvid.icu`), and native `yt-dlp` 18+ sites (PornHub, XVideos, XHamster, SpankBang, Eporner)**, built with **Tauri v2** (Rust + WebView2 + React + TypeScript + Tailwind CSS v4) and bundled `yt-dlp.exe` + `ffmpeg.exe` sidecars.

> **For Contributors & AI Tools**: Read [`CONTRIBUTING.md`](./CONTRIBUTING.md), [`AGENTS.md`](./AGENTS.md), and [`SECURITY.md`](./SECURITY.md) for architecture/security rules, and keep [`PROGRESS.md`](./PROGRESS.md) updated after every change.

---

## Core Capabilities

- **Clipboard Auto-Detect & Single-VOD-Only Guard**: Detects YouTube, Twitch, Facebook, Instagram, TikTok, X, jav.guru, Sulasok TV (`sulasok.mom` / `sulasokvid.icu` / `sulasok.tv`), PornHub, XVideos, XHamster, SpankBang, and Eporner links on window focus or paste with brand-colored platform badges. Strictly enforces **single-VOD-only** downloads — automatically upgrading `http://` to `https://`, blocking non-80/443 ports, rejecting playlists, channels, search/feed/profile/category listings, active livestreams (`is_live`), and scheduled premieres (`is_upcoming`), while allowing finished VODs (`was_live` / `post_live`). For `jav.guru` and `Sulasok TV`, a built-in Rust resolver extracts embedded player/HLS stream URLs + `--referer` (with bounded `curl.exe` reads, DNS-public SSRF verification, and clean failure on anti-bot/CAPTCHA pages) before handing off to `yt-dlp`.
- **3-Column Swiss Multi-Select**:
  - `01 VIDEO` — Progressive streams downloaded directly; DASH 720p–4K paired with native audio via lossless stream-copy remux (`ffmpeg -c copy`).
  - `02 AUDIO ONLY` — Raw native `.m4a` / `.webm` streams (strictly no transcoding).
  - `03 SUBTITLES` — Raw `.vtt` / `.srt` manual and auto-generated caption tracks with language filter.
- **Concurrent Download Engine & Resource Guards**:
  - Dynamic **Tokio `Semaphore`** concurrency (default `4`, configurable `1–8`).
  - **Safe Host Pacing & Rate-Limit Protection**: Toggleable **max 3 concurrent tasks per site** (default ON, includes subtitles, keyed on server-validated platform), a `2s` `analyze_url` cooldown, and automatic `--sleep-requests 1` whenever cookies are configured and passed.
  - **Bandwidth, File-Size & Disk Preflight Caps**:
    - Speed limit preset buttons (`500 KB/s`–`25 MB/s`, `MAX`) synced with a 20-stop range slider (`100 KB/s`–`100 MB/s` / `UNLIMITED`) passed to `--limit-rate`.
    - Configurable **Max File Size Cap** (default `8 GB`, `0` = unlimited, UI presets `2/4/8/16/32 GB / MAX`, backend cap `256 GB`) enforced via both `--max-filesize` and live cumulative DASH byte monitoring.
    - Preflight disk-space check requiring `>= 2× estimated size + 512 MiB` (or `>= 1 GiB` when size is unknown, minimum `512 MiB` floor).
  - **Hidden same-drive staging** (`<output_dir>/.clipperino-tmp/job-<id>/`) with 5-attempt backoff cleanup, startup stale-folder sweep, `90s` zero-progress stall watchdog, `10 min` remux ceiling, and active-download close confirmation.
  - **Collision-free final filenames** with lock-protected atomic placement.
  - **Hidden Windows subprocesses** (`CREATE_NO_WINDOW`, `--ignore-config`) with **full process-tree cancellation** (`System32\taskkill.exe /F /T /PID`).
- **Cookies Support**: Optional browser cookies (`Firefox`, `Edge`, `Chrome`, `Brave`) plus Netscape `cookies.txt` file fallback.
- **Queue & Reliability**: Weighted two-leg DASH progress bar, 1-click Retry for errored/cancelled tasks, and atomic persistent download history.
- **Built-in Updaters & Shortcuts**: SHA-256-verified in-app `yt-dlp` updater, Tauri v2 Minisign-signed app auto-checker / auto-updater / manual updater, and customizable keyboard shortcuts in Settings.
- **Swiss UI & Color Themes**: Dark Mode default + 1-click Light Mode toggle, 6 built-in Swiss color presets (`Vermilion`, `Cobalt`, `Emerald`, `Amber`, `Violet`, `Mono`) plus a Custom theme with Accent/Canvas/Surface color pickers, `0–2px` geometry, exposed `1px` hairlines, bundled IBM Plex Sans + IBM Plex Mono (`tabular-nums`).

---

## Sidecars & Runtime Notes

- **Bundled Sidecars (`yt-dlp.exe` & `ffmpeg.exe`)**: Shipped inside Windows release installers. For local development, run `.\scripts\fetch-sidecars.ps1` (verifies upstream SHA-256 manifests before installing). If bundled sidecars are absent locally, Clipperino falls back to `PATH` for read-only invocation (the in-app updater only replaces bundled sidecars).
- **Optional Node.js Runtime**: If `node.exe` is detected on `PATH`, Clipperino automatically passes `--js-runtimes node` to `yt-dlp` to assist YouTube EJS challenge solving. If Node.js is not installed on an end-user machine, the flag is omitted cleanly and `yt-dlp` uses its default extractors/runtimes.

---

## Documentation

- [`PROGRESS.md`](./PROGRESS.md) — Live status snapshot, completed milestones, verification log, changelog, and backlog.
- [`AGENTS.md`](./AGENTS.md) — Architecture map, strict no-reencode & process rules, Tauri IPC contract, and cross-tool sync rules.
- [`SECURITY.md`](./SECURITY.md) — Vulnerability reporting, subprocess/SSRF isolation, single-VOD enforcement, and sidecar SHA-256 verification.
- [`CONTRIBUTING.md`](./CONTRIBUTING.md) — Local setup, build checks, and pull request guidelines.
- [`LICENSE`](./LICENSE) — GNU General Public License v3.0 (`GPL-3.0`).

---

## Development & Build (Windows PowerShell)

```powershell
# 1. Install frontend dependencies
pnpm install

# 2. Download & SHA-256 verify yt-dlp & FFmpeg sidecars into src-tauri/binaries/
.\scripts\fetch-sidecars.ps1

# 3. Run desktop app in development mode
pnpm tauri dev

# 4. Run checks (frontend tests + build + Rust unit/security tests)
pnpm test
pnpm run build
cargo test --manifest-path src-tauri/Cargo.toml --lib
cargo check --manifest-path src-tauri/Cargo.toml

# 5a. Build local unsigned Windows executable & installers (no signing key required)
pnpm tauri build --config '{"bundle":{"createUpdaterArtifacts":false}}'

# 5b. Build signed release artifacts (.exe, .msi, NSIS, .sig) with Minisign key
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content "$env:USERPROFILE\.tauri\clipperino.key" -Raw
pnpm tauri build
```

> **Signing Note**: Because `src-tauri/tauri.conf.json` sets `"createUpdaterArtifacts": true`, a bare `pnpm tauri build` requires `TAURI_SIGNING_PRIVATE_KEY` (and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if encrypted). Use step `5a` for unsigned local builds.

### Production Build Artifacts (`v0.1.2`)
- Standalone executable: `src-tauri/target/release/clipperino.exe`
- MSI Installer: `src-tauri/target/release/bundle/msi/Clipperino_0.1.2_x64_en-US.msi`
- NSIS Installer: `src-tauri/target/release/bundle/nsis/Clipperino_0.1.2_x64-setup.exe`
- Portable Archives (`.zip` / `.7z`): built via `.\scripts\package-portable.ps1`

---

## License

Clipperino is licensed under the **GNU General Public License v3.0** ([`LICENSE`](./LICENSE)), matching the bundled BtbN GPL `ffmpeg.exe` binary distributed in Windows releases.
