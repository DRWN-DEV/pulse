<#
.SYNOPSIS
    Generates a Tauri v2 updater manifest (latest.json) for Pulse Windows releases.
.DESCRIPTION
    Reads the app version from src-tauri/tauri.conf.json, locates the Ed25519 signature
    files emitted by tauri build (NSIS .exe.sig and optional MSI .msi.sig), extracts
    release notes from CHANGELOG.md as UTF-8, and writes a UTF-8 (no BOM) latest.json
    for GitHub Releases.
#>
param(
    [string]$Repo = "DRWN-DEV/pulse",
    [string]$Notes = "",
    [string]$OutputPath = ""
)

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$confPath = Join-Path $repoRoot "src-tauri\tauri.conf.json"
$conf = [System.IO.File]::ReadAllText($confPath, [System.Text.Encoding]::UTF8) | ConvertFrom-Json
$version = [string]$conf.version
$tag = "v$version"

$nsisDir = Join-Path $repoRoot "src-tauri\target\release\bundle\nsis"
$msiDir = Join-Path $repoRoot "src-tauri\target\release\bundle\msi"

$nsisName = "Pulse_${version}_x64-setup.exe"
$nsisSigPath = Join-Path $nsisDir "$nsisName.sig"

if (-not (Test-Path $nsisSigPath)) {
    throw "NSIS signature file not found at $nsisSigPath. Ensure TAURI_SIGNING_PRIVATE_KEY is set when running 'npx tauri build'."
}

$nsisSig = ([System.IO.File]::ReadAllText($nsisSigPath, [System.Text.Encoding]::UTF8)).Trim()
if ([string]::IsNullOrWhiteSpace($nsisSig)) {
    throw "Signature file $nsisSigPath is empty."
}

if ([string]::IsNullOrWhiteSpace($Notes)) {
    $changelogPath = Join-Path $repoRoot "CHANGELOG.md"
    if (Test-Path $changelogPath) {
        $raw = [System.IO.File]::ReadAllText($changelogPath, [System.Text.Encoding]::UTF8)
        $escapedVer = [regex]::Escape($version)
        $pattern = "(?ms)^## \[$escapedVer\][^\r\n]*\r?\n(.*?)(?=^## \[|\z)"
        $match = [regex]::Match($raw, $pattern)
        if ($match.Success) {
            $Notes = $match.Groups[1].Value.Trim()
        }
    }
    if ([string]::IsNullOrWhiteSpace($Notes)) {
        $Notes = "Pulse $tag - Signed update with performance improvements and bug fixes."
    }
}

$nsisUrl = "https://github.com/$Repo/releases/download/$tag/$nsisName"
$pubDate = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")

$platforms = [ordered]@{
    "windows-x86_64"      = [ordered]@{
        signature = $nsisSig
        url       = $nsisUrl
    }
    "windows-x86_64-nsis" = [ordered]@{
        signature = $nsisSig
        url       = $nsisUrl
    }
}

$msiName = "Pulse_${version}_x64_en-US.msi"
$msiSigPath = Join-Path $msiDir "$msiName.sig"
if (Test-Path $msiSigPath) {
    $msiSig = ([System.IO.File]::ReadAllText($msiSigPath, [System.Text.Encoding]::UTF8)).Trim()
    if (-not [string]::IsNullOrWhiteSpace($msiSig)) {
        $msiUrl = "https://github.com/$Repo/releases/download/$tag/$msiName"
        $platforms["windows-x86_64-msi"] = [ordered]@{
            signature = $msiSig
            url       = $msiUrl
        }
    }
}

$manifest = [ordered]@{
    version   = $version
    notes     = $Notes
    pub_date  = $pubDate
    platforms = $platforms
}

if ([string]::IsNullOrWhiteSpace($OutputPath)) {
    $OutputPath = Join-Path $repoRoot "src-tauri\target\release\bundle\latest.json"
}

$json = $manifest | ConvertTo-Json -Depth 5
$utf8NoBom = New-Object System.Text.UTF8Encoding $false
[System.IO.File]::WriteAllText($OutputPath, $json + "`n", $utf8NoBom)

Write-Host "Generated Tauri v2 updater manifest: $OutputPath" -ForegroundColor Green
Write-Host "  Version   : $version"
Write-Host "  Platforms : $($platforms.Keys -join ', ')"
Write-Host "  NSIS URL  : $nsisUrl"
