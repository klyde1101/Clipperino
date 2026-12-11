<#
.SYNOPSIS
    Packages a standalone portable Windows x64 .zip for Clipperino.

.DESCRIPTION
    Collects the release clipperino.exe, bundled yt-dlp.exe, ffmpeg.exe, and LICENSE
    into a clean portable folder and compresses it to:
    src-tauri\target\release\bundle\Clipperino_<Version>_x64_portable.zip
#>
[CmdletBinding()]
param(
    [string]$Version = ""
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
if (-not $Version) {
    $tauriConf = Get-Content (Join-Path $RepoRoot "src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json
    $Version = [string]$tauriConf.version
}

$ReleaseDir = Join-Path $RepoRoot "src-tauri\target\release"
$BundleDir  = Join-Path $ReleaseDir "bundle"
$BinDir     = Join-Path $RepoRoot "src-tauri\binaries"
$Triple     = "x86_64-pc-windows-msvc"

$AppExe  = Join-Path $ReleaseDir "clipperino.exe"
$YtSrc   = Join-Path $BinDir "yt-dlp-$Triple.exe"
$FfSrc   = Join-Path $BinDir "ffmpeg-$Triple.exe"
$License = Join-Path $RepoRoot "LICENSE"

foreach ($p in @($AppExe, $YtSrc, $FfSrc, $License)) {
    if (-not (Test-Path $p -PathType Leaf)) {
        throw "Required file missing for portable package: $p"
    }
}

$StageName = "Clipperino_${Version}_x64_portable"
$StageDir  = Join-Path $BundleDir $StageName
$ZipPath   = Join-Path $BundleDir "$StageName.zip"

New-Item -ItemType Directory -Force -Path $BundleDir | Out-Null
if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
if (Test-Path $ZipPath)  { Remove-Item -Force $ZipPath }

New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
try {
    Copy-Item -Path $AppExe  -Destination (Join-Path $StageDir "clipperino.exe")
    Copy-Item -Path $YtSrc   -Destination (Join-Path $StageDir "yt-dlp.exe")
    Copy-Item -Path $FfSrc   -Destination (Join-Path $StageDir "ffmpeg.exe")
    Copy-Item -Path $License -Destination (Join-Path $StageDir "LICENSE")

    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [System.IO.Compression.ZipFile]::CreateFromDirectory(
        $StageDir,
        $ZipPath,
        [System.IO.Compression.CompressionLevel]::Optimal,
        $true
    )
    $sizeMb = [math]::Round((Get-Item $ZipPath).Length / 1MB, 2)
    Write-Host "Portable package created: $ZipPath ($sizeMb MB)" -ForegroundColor Green
} finally {
    if (Test-Path $StageDir) {
        Remove-Item -Recurse -Force $StageDir -ErrorAction SilentlyContinue
    }
}
