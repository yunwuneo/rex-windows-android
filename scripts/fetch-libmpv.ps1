param(
    [string]$ReleaseTag = "20261204",
    [string]$ArchiveName = "mpv-dev-x86_64-20261204-git-97f1d50712.7z",
    [string]$ExpectedDllSha256 = "c9df787df3da482524d5156819b5dbd348fc7daa9b93f2d35f5dad234b1eb1ea",
    [switch]$SkipHashCheck
)

$ErrorActionPreference = "Stop"

if (-not $ExpectedDllSha256 -or [string]::IsNullOrWhiteSpace($ExpectedDllSha256)) {
    if ($SkipHashCheck) {
        Write-Warning "Skipping SHA-256 verification because -SkipHashCheck was explicitly provided."
    } else {
        throw "ExpectedDllSha256 is required. Pass -ExpectedDllSha256 <sha256> or explicitly opt in with -SkipHashCheck."
    }
}

$repoRoot = Split-Path -Parent $PSScriptRoot
$resourcesDir = Join-Path $repoRoot "src-tauri\resources"
$targetDll = Join-Path $resourcesDir "libmpv-2.dll"

if (Test-Path $targetDll) {
    $existingHash = (Get-FileHash -Path $targetDll -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($SkipHashCheck) {
        Write-Warning "libmpv-2.dll already exists (SHA-256: $existingHash); hash verification skipped via -SkipHashCheck."
        exit 0
    }
    if ($existingHash -eq $ExpectedDllSha256.Trim().ToLowerInvariant()) {
        Write-Host "libmpv-2.dll already exists and matches SHA-256 ($existingHash)"
        exit 0
    }
    throw "Existing libmpv-2.dll SHA-256 mismatch! Expected $ExpectedDllSha256, got $existingHash"
}

New-Item -ItemType Directory -Force -Path $resourcesDir | Out-Null
$tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("rex-libmpv-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $tempDir | Out-Null

try {
    $url = "https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/$ReleaseTag/$ArchiveName"
    $archivePath = Join-Path $tempDir $ArchiveName
    Write-Host "Downloading $url ..."
    Invoke-WebRequest -Uri $url -OutFile $archivePath

    Write-Host "Extracting libmpv-2.dll via tar.exe ..."
    & tar.exe -xf $archivePath -C $tempDir libmpv-2.dll
    if ($LASTEXITCODE -ne 0) {
        throw "tar.exe failed with exit code $LASTEXITCODE"
    }

    $extractedDll = Join-Path $tempDir "libmpv-2.dll"
    $actualHash = (Get-FileHash -Path $extractedDll -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($SkipHashCheck) {
        Write-Warning "Downloaded libmpv-2.dll (SHA-256: $actualHash); hash verification skipped via -SkipHashCheck."
    } elseif ($actualHash -ne $ExpectedDllSha256.Trim().ToLowerInvariant()) {
        throw "Downloaded libmpv-2.dll SHA-256 mismatch! Expected $ExpectedDllSha256, got $actualHash"
    }

    Copy-Item $extractedDll $targetDll -Force
    Write-Host "Installed $targetDll (SHA-256: $actualHash)"
}
finally {
    Remove-Item -Recurse -Force $tempDir -ErrorAction SilentlyContinue
}
