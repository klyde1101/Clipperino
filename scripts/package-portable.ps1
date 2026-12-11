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
$SevenZPath = Join-Path $BundleDir "$StageName.7z"

New-Item -ItemType Directory -Force -Path $BundleDir | Out-Null
if (Test-Path $StageDir)   { Remove-Item -Recurse -Force $StageDir }
if (Test-Path $ZipPath)    { Remove-Item -Force $ZipPath }
if (Test-Path $SevenZPath) { Remove-Item -Force $SevenZPath }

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
    Write-Host "Portable ZIP created: $ZipPath ($sizeMb MB)" -ForegroundColor Green

    # Also build a compact .7z portable archive when 7-Zip is available (pre-installed on GitHub Actions windows-latest)
    $sevenZip = (Get-Command "7z.exe" -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -First 1)
    if (-not $sevenZip -and (Test-Path "C:\Program Files\7-Zip\7z.exe")) {
        $sevenZip = "C:\Program Files\7-Zip\7z.exe"
    }
    if ($sevenZip) {
        & $sevenZip a -t7z -mx=7 $SevenZPath $StageDir | Out-Null
        if ($LASTEXITCODE -eq 0 -and (Test-Path $SevenZPath)) {
            $sz7Mb = [math]::Round((Get-Item $SevenZPath).Length / 1MB, 2)
            Write-Host "Portable 7Z created : $SevenZPath ($sz7Mb MB)" -ForegroundColor Green
        }
    }
} finally {
    if (Test-Path $StageDir) {
        Remove-Item -Recurse -Force $StageDir -ErrorAction SilentlyContinue
    }
}
