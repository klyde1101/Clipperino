# Contributing to Clipperino

Thank you for contributing to **Clipperino**! Read [`AGENTS.md`](./AGENTS.md) (single source of truth for architecture, security, and IPC constraints), [`SECURITY.md`](./SECURITY.md), and [`PROGRESS.md`](./PROGRESS.md) before opening a pull request.

---

## 1. Prerequisites (Windows x64)

1. **Node.js** (v20+) and **pnpm** (v10+)
2. **Rust** (`rustup` stable MSVC toolchain):
   ```powershell
   winget install --id Rustlang.Rustup -e
   ```
3. **Visual Studio 2022 Build Tools** (Desktop development with C++ / `VCTools` + Windows 10/11 SDK):
   ```powershell
   winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--wait --passive --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
   ```
4. **WebView2 Runtime** (pre-installed on Windows 11).

---

## 2. Local Setup

```powershell
# 1. Install frontend packages
pnpm install

# 2. Download & SHA-256 verify required yt-dlp and FFmpeg sidecars into src-tauri/binaries/
.\scripts\fetch-sidecars.ps1

# 3. Launch in desktop development mode
pnpm tauri dev
```

> **Note**: Do not open `http://localhost:1420/` directly in a standard web browser; Tauri IPC (`window.__TAURI_INTERNALS__`) is only available inside the native desktop window launched by `pnpm tauri dev`.

---

## 3. Verification Commands

Run these checks before submitting a pull request:

```powershell
# Frontend unit & security tests
pnpm test

# TypeScript typecheck + Vite production bundle
pnpm run build

# Rust unit & security tests (`--lib` runs cleanly even while `pnpm tauri dev` is open)
cargo test --manifest-path src-tauri/Cargo.toml --lib
cargo check --manifest-path src-tauri/Cargo.toml

# Local unsigned Windows desktop build (skips updater signature artifacts)
pnpm tauri build --config '{"bundle":{"createUpdaterArtifacts":false}}'

# Signed release build (required when createUpdaterArtifacts is true)
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content "$env:USERPROFILE\.tauri\clipperino.key" -Raw
pnpm tauri build
```

---

## 4. Architecture & Security Rules

[`AGENTS.md`](./AGENTS.md) and [`SECURITY.md`](./SECURITY.md) are the canonical sources of truth for all technical and security constraints. Key highlights:

- **Strict No-Reencode Policy**: Direct progressive video, lossless DASH remux (`Merger+ffmpeg:-c copy`), raw `.m4a`/`.webm` audio, raw `.vtt`/`.srt` subtitles. Never introduce `--recode-video` or audio transcoding.
- **Staging & Cleanup**: Every task stages inside Windows-hidden `<output_dir>/.clipperino-tmp/job-<task_id>/` for same-drive atomic rename, with 5-attempt backoff cleanup and startup stale-dir sweeping.
- **Process Isolation & Guards**: All subprocesses use `CREATE_NO_WINDOW`, `--ignore-config`, `--no-playlist --playlist-items 1`, `--` URL separation, System32 `taskkill.exe /F /T` + `curl.exe`, single-VOD URL validation, Safe Host Pacing (max 3/site), and 90s stall / 10m remux watchdogs. See [`AGENTS.md`](./AGENTS.md#3-non-negotiable-technical-constraints) for the full contract.
- **Swiss Style UI & Licensing**: Maintain `0–2px` geometry, `1px` hairlines, bundled IBM Plex fonts, Dark/Light + 6 color presets + custom theme parity, and **GPL-3.0** compliance (`LICENSE`) matching bundled BtbN GPL `ffmpeg.exe`.

---

## 5. Pull Request Checklist

- [ ] `pnpm test` passes with zero failures.
- [ ] `pnpm run build` passes with zero errors.
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml --lib` and `cargo check --manifest-path src-tauri/Cargo.toml` pass with zero warnings.
- [ ] [`PROGRESS.md`](./PROGRESS.md) is updated with the changelog entry and verification results.
- [ ] [`AGENTS.md`](./AGENTS.md), [`README.md`](./README.md), and [`SECURITY.md`](./SECURITY.md) are updated if commands, limits, settings, or security boundaries changed.
