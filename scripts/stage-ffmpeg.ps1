<#
.SYNOPSIS
  Stages FFmpeg and FFprobe binaries into src-tauri/resources/bin/ so Tauri NSIS/MSI
  installers bundle media & Video Intelligence dependencies out-of-the-box.
.DESCRIPTION
  Checks local PATH first; if not installed locally (e.g. clean CI runner), downloads the
  official Gyan.dev ffmpeg-release-essentials.zip and extracts ffmpeg.exe + ffprobe.exe.
#>
$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$DestDir = Join-Path $RepoRoot "src-tauri\resources\bin"
New-Item -ItemType Directory -Force -Path $DestDir | Out-Null

$DestFfmpeg = Join-Path $DestDir "ffmpeg.exe"
$DestFfprobe = Join-Path $DestDir "ffprobe.exe"

if ((Test-Path $DestFfmpeg) -and (Test-Path $DestFfprobe)) {
    Write-Host "[stage-ffmpeg] Bundled ffmpeg.exe & ffprobe.exe already staged in $DestDir" -ForegroundColor Green
    exit 0
}

$LocalFfmpeg = (Get-Command ffmpeg -ErrorAction SilentlyContinue).Source
$LocalFfprobe = (Get-Command ffprobe -ErrorAction SilentlyContinue).Source

if ($LocalFfmpeg -and $LocalFfprobe -and (Test-Path $LocalFfmpeg) -and (Test-Path $LocalFfprobe)) {
    Write-Host "[stage-ffmpeg] Copying local FFmpeg binaries from $(Split-Path $LocalFfmpeg -Parent)..." -ForegroundColor Cyan
    Copy-Item $LocalFfmpeg $DestFfmpeg -Force
    Copy-Item $LocalFfprobe $DestFfprobe -Force
} else {
    $Url = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip"
    $TmpZip = Join-Path $env:TEMP "pulse-ffmpeg-essentials.zip"
    $TmpExtract = Join-Path $env:TEMP "pulse-ffmpeg-extract"
    Write-Host "[stage-ffmpeg] Downloading official FFmpeg Essentials from $Url..." -ForegroundColor Cyan
    curl.exe -L -f --retry 3 -o $TmpZip $Url
    if ($LASTEXITCODE -ne 0) { throw "Failed downloading FFmpeg Essentials" }
    if (Test-Path $TmpExtract) { Remove-Item $TmpExtract -Recurse -Force }
    Expand-Archive -Path $TmpZip -DestinationPath $TmpExtract -Force
    $FoundFfmpeg = Get-ChildItem $TmpExtract -Filter "ffmpeg.exe" -Recurse | Select-Object -First 1
    $FoundFfprobe = Get-ChildItem $TmpExtract -Filter "ffprobe.exe" -Recurse | Select-Object -First 1
    if (-not $FoundFfmpeg -or -not $FoundFfprobe) {
        throw "Could not locate ffmpeg.exe / ffprobe.exe inside downloaded archive"
    }
    Copy-Item $FoundFfmpeg.FullName $DestFfmpeg -Force
    Copy-Item $FoundFfprobe.FullName $DestFfprobe -Force
    Remove-Item $TmpZip -Force -ErrorAction SilentlyContinue
    Remove-Item $TmpExtract -Recurse -Force -ErrorAction SilentlyContinue
}

Get-Item $DestFfmpeg, $DestFfprobe | ForEach-Object {
    Write-Host ("[stage-ffmpeg] Staged {0} ({1:N1} MB)" -f $_.Name, ($_.Length / 1MB)) -ForegroundColor Green
}
