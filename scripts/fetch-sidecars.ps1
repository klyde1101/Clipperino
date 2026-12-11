<#
.SYNOPSIS
    Downloads and SHA-256-verifies Windows x64 sidecar binaries (yt-dlp and FFmpeg GPL) for Clipperino.

.DESCRIPTION
    Tauri v2 bundles externalBin sidecars from src-tauri/binaries/ using the target-triple suffix.
    Matches src-tauri/src/sidecar.rs security controls:
      - Uses %SystemRoot%\System32\curl.exe explicitly
      - Pins HTTPS-only requests and redirects (--proto =https --proto-redir =https)
      - Enforces explicit --max-filesize caps
      - Stages downloads inside src-tauri/binaries/ (never world-writable %TEMP%)
      - Verifies SHA-256 digests against upstream release checksums before executing or installing

.PARAMETER Force
    Re-download and overwrite sidecars even if they already exist locally.

.EXAMPLE
    .\scripts\fetch-sidecars.ps1
    .\scripts\fetch-sidecars.ps1 -Force
#>
[CmdletBinding()]
param(
    [switch]$Force
)

$ErrorActionPreference = "Stop"

$CurlBin = Join-Path $env:SystemRoot "System32\curl.exe"
if (-not (Test-Path $CurlBin -PathType Leaf)) {
    throw "System32 curl.exe not found at $CurlBin"
}

$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
$BinDir = Join-Path $RepoRoot "src-tauri\binaries"
$Triple = "x86_64-pc-windows-msvc"

$YtDlpTarget = Join-Path $BinDir "yt-dlp-$Triple.exe"
$FfmpegTarget = Join-Path $BinDir "ffmpeg-$Triple.exe"

New-Item -ItemType Directory -Force -Path $BinDir | Out-Null

function Get-ManifestSha256 {
    param(
        [Parameter(Mandatory)][string]$ManifestText,
        [Parameter(Mandatory)][string]$FileName
    )
    foreach ($line in ($ManifestText -split "`r?`n")) {
        $trimmed = $line.Trim()
        if (-not $trimmed) { continue }
        $parts = $trimmed -split "\s+", 2
        if ($parts.Length -lt 2) { continue }
        $hash = $parts[0].ToLowerInvariant()
        $name = $parts[1].Trim().TrimStart('*')
        if ($name -eq $FileName -and $hash -match '^[0-9a-f]{64}$') {
            return $hash
        }
    }
    throw "Checksum manifest did not contain a valid SHA-256 entry for $FileName"
}

function Assert-Sha256 {
    param(
        [Parameter(Mandatory)][string]$FilePath,
        [Parameter(Mandatory)][string]$ExpectedHash,
        [Parameter(Mandatory)][string]$Label
    )
    $actual = (Get-FileHash -Path $FilePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $ExpectedHash.ToLowerInvariant()) {
        Remove-Item -Path $FilePath -Force -ErrorAction SilentlyContinue
        throw "SHA-256 verification FAILED for $Label (expected $ExpectedHash, got $actual)."
    }
    return $actual
}

# 1. Fetch yt-dlp (pinned latest GitHub release tag + SHA2-256SUMS verification)
if ($Force -or -not (Test-Path $YtDlpTarget)) {
    Write-Host "[1/2] Resolving latest yt-dlp release & SHA2-256SUMS..." -ForegroundColor Cyan
    $releaseJson = & $CurlBin -fsSL --proto =https --proto-redir =https --max-filesize 1048576 --max-time 20 -H "User-Agent: Clipperino" "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest"
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to query yt-dlp latest release API (curl exit code $LASTEXITCODE)"
    }
    $releaseObj = $releaseJson | ConvertFrom-Json
    $tag = [string]$releaseObj.tag_name
    if ($tag -notmatch '^[A-Za-z0-9][A-Za-z0-9._-]{0,31}$') {
        throw "Invalid yt-dlp release tag: $tag"
    }

    $sumsUrl = "https://github.com/yt-dlp/yt-dlp/releases/download/$tag/SHA2-256SUMS"
    $sumsText = (& $CurlBin -fsSL --proto =https --proto-redir =https --max-filesize 1048576 --max-time 20 $sumsUrl) -join "`n"
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to fetch yt-dlp SHA2-256SUMS (curl exit code $LASTEXITCODE)"
    }
    $expectedYtHash = Get-ManifestSha256 -ManifestText $sumsText -FileName "yt-dlp.exe"

    $stagedYt = Join-Path $BinDir (".yt-dlp-staging-" + [guid]::NewGuid().ToString("N") + ".exe")
    try {
        Write-Host "      Downloading yt-dlp.exe ($tag)..." -ForegroundColor Cyan
        $binUrl = "https://github.com/yt-dlp/yt-dlp/releases/download/$tag/yt-dlp.exe"
        & $CurlBin -fL --proto =https --proto-redir =https --max-filesize 104857600 --retry 3 --max-time 180 $binUrl -o $stagedYt
        if ($LASTEXITCODE -ne 0) {
            throw "Failed to download yt-dlp.exe (curl exit code $LASTEXITCODE)"
        }
        $verifiedYtHash = Assert-Sha256 -FilePath $stagedYt -ExpectedHash $expectedYtHash -Label "yt-dlp.exe ($tag)"
        Move-Item -Path $stagedYt -Destination $YtDlpTarget -Force
        Write-Host "      yt-dlp SHA-256 verified: $verifiedYtHash" -ForegroundColor Green
    } finally {
        if (Test-Path $stagedYt) {
            Remove-Item -Path $stagedYt -Force -ErrorAction SilentlyContinue
        }
    }
} else {
    Write-Host "[1/2] yt-dlp sidecar already present (use -Force to re-download)." -ForegroundColor DarkGray
}

# 2. Fetch FFmpeg (BtbN Win64 GPL build + checksums.sha256 verification)
if ($Force -or -not (Test-Path $FfmpegTarget)) {
    $ffZipName = "ffmpeg-master-latest-win64-gpl.zip"
    Write-Host "[2/2] Fetching BtbN FFmpeg checksums.sha256..." -ForegroundColor Cyan
    $ffSumsUrl = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/checksums.sha256"
    $ffSumsText = (& $CurlBin -fsSL --proto =https --proto-redir =https --max-filesize 1048576 --max-time 20 $ffSumsUrl) -join "`n"
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to fetch FFmpeg checksums.sha256 (curl exit code $LASTEXITCODE)"
    }
    $expectedFfZipHash = Get-ManifestSha256 -ManifestText $ffSumsText -FileName $ffZipName

    $stagedZip = Join-Path $BinDir (".ffmpeg-staging-" + [guid]::NewGuid().ToString("N") + ".zip")
    $stagedFf = Join-Path $BinDir (".ffmpeg-staging-" + [guid]::NewGuid().ToString("N") + ".exe")
    try {
        Write-Host "      Downloading $ffZipName..." -ForegroundColor Cyan
        $ffZipUrl = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/$ffZipName"
        & $CurlBin -fL --proto =https --proto-redir =https --max-filesize 314572800 --retry 3 --max-time 300 $ffZipUrl -o $stagedZip
        if ($LASTEXITCODE -ne 0) {
            throw "Failed to download FFmpeg archive (curl exit code $LASTEXITCODE)"
        }

        $verifiedZipHash = Assert-Sha256 -FilePath $stagedZip -ExpectedHash $expectedFfZipHash -Label $ffZipName
        Write-Host "      FFmpeg archive SHA-256 verified: $verifiedZipHash" -ForegroundColor Green

        Write-Host "      Extracting bin/ffmpeg.exe..." -ForegroundColor Cyan
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $zip = [System.IO.Compression.ZipFile]::OpenRead($stagedZip)
        try {
            $entry = $zip.Entries | Where-Object { $_.FullName -like "*/bin/ffmpeg.exe" } | Select-Object -First 1
            if (-not $entry) {
                throw "bin/ffmpeg.exe not found inside downloaded archive."
            }
            [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $stagedFf, $true)
        } finally {
            $zip.Dispose()
        }

        $extractedFfHash = (Get-FileHash -Path $stagedFf -Algorithm SHA256).Hash.ToLowerInvariant()
        Move-Item -Path $stagedFf -Destination $FfmpegTarget -Force
        Write-Host "      ffmpeg.exe extracted (SHA-256: $extractedFfHash)" -ForegroundColor Green
    } finally {
        if (Test-Path $stagedZip) {
            Remove-Item -Path $stagedZip -Force -ErrorAction SilentlyContinue
        }
        if (Test-Path $stagedFf) {
            Remove-Item -Path $stagedFf -Force -ErrorAction SilentlyContinue
        }
    }
} else {
    Write-Host "[2/2] ffmpeg sidecar already present (use -Force to re-download)." -ForegroundColor DarkGray
}

# 3. Verify executables after checksum verification
Write-Host "`nVerifying bundled sidecars:" -ForegroundColor Green
$ytVer = & $YtDlpTarget --version
$ffVer = (& $FfmpegTarget -version | Select-Object -First 1)
Write-Host "  yt-dlp : $ytVer ($YtDlpTarget)"
Write-Host "  ffmpeg : $ffVer ($FfmpegTarget)"
