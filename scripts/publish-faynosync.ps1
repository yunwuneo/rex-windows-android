[CmdletBinding()]
param(
    [string]$ApiUrl = 'https://updates.neo7.cn',
    [string]$AppName = 'Rex',
    [string]$Version,
    [ValidateSet('beta', 'stable')]
    [string]$Channel = 'beta',
    [ValidateSet('windows', 'android', 'android-tv')]
    [string[]]$Targets = @('windows', 'android', 'android-tv'),
    [ValidateSet('tauri', 'manual')]
    [string]$WindowsUpdater = 'tauri',
    [string]$TokenFile,
    [string]$ChangelogFile,
    [string]$Changelog,
    [bool]$Publish = $true,
    [bool]$Critical = $false,
    [string]$WindowsArtifact,
    [string]$WindowsSignatureFile,
    [string]$AndroidMobileApk = 'android\app\build\outputs\apk\mobile\release\app-mobile-release.apk',
    [string]$AndroidTvApk = 'android\app\build\outputs\apk\tv\release\app-tv-release.apk',
    [switch]$VerifyDownload,
    [switch]$SkipVersionCheck,
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Net.Http

function Assert-SafeHttpsUri([string]$RawUrl, [string]$Label, [Uri]$BaseUri = $null) {
    $uri = $null
    if ($null -ne $BaseUri) {
        if (-not [Uri]::TryCreate($BaseUri, $RawUrl, [ref]$uri)) {
            throw "Invalid $Label URL."
        }
    } elseif (-not [Uri]::TryCreate($RawUrl, [UriKind]::Absolute, [ref]$uri)) {
        throw "Invalid $Label URL."
    }
    if ($uri.Scheme -ne 'https' -or -not [string]::IsNullOrEmpty($uri.UserInfo) -or [string]::IsNullOrWhiteSpace($uri.Host)) {
        throw "Unsafe $Label URL: only HTTPS without userinfo is allowed."
    }
    return $uri
}

function Format-SafeUri([Uri]$Uri) {
    $portPart = if ($Uri.IsDefaultPort) { '' } else { ":$($Uri.Port)" }
    return "{0}://{1}{2}{3}" -f $Uri.Scheme, $Uri.Host, $portPart, $Uri.AbsolutePath
}

function Test-SameOrigin([Uri]$A, [Uri]$B) {
    return ($A.Scheme.Equals($B.Scheme, [StringComparison]::OrdinalIgnoreCase)) `
        -and ($A.Host.Equals($B.Host, [StringComparison]::OrdinalIgnoreCase)) `
        -and ($A.Port -eq $B.Port)
}

function Redact-ErrorText([string]$Text) {
    if ([string]::IsNullOrEmpty($Text)) { return '' }
    $redacted = [regex]::Replace($Text, '(?i)([?&](?:sig|signature|token|x-amz-signature|x-amz-security-token|x-oss-signature|x-oss-security-token|x-oss-credential|ossaccesskeyid|security-token)=)[^&\s"'']+', '$1[REDACTED]')
    $redacted = [regex]::Replace($redacted, '(?is)(<(?:OSSAccessKeyId|Signature|SignatureProvided|AWSAccessKeyId|SecurityToken)>)[^<]*(</(?:OSSAccessKeyId|Signature|SignatureProvided|AWSAccessKeyId|SecurityToken)>)', '$1[REDACTED]$2')
    if ($redacted.Length -gt 600) { return $redacted.Substring(0, 600) + '...(truncated)' }
    return $redacted
}

function Assert-TauriSignatureVersion([string]$SigBase64, [string]$ExpectedVersion, [string]$SigPath) {
    try {
        $decoded = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($SigBase64.Trim()))
    } catch {
        throw "Invalid base64 Minisign signature in $SigPath"
    }
    $lines = $decoded -split "`r?`n"
    $trusted = @($lines | Where-Object { $_ -like 'trusted comment:*' } | Select-Object -First 1)
    if (-not $trusted -or $trusted.Count -eq 0) {
        throw "Minisign signature in $SigPath is missing a trusted comment line."
    }
    $pattern = "(?:^|\t|\s)version:v?$([regex]::Escape($ExpectedVersion))(?:\t|$)"
    if ($trusted[0] -notmatch $pattern) {
        throw "Minisign signature in $SigPath does not bind version:$ExpectedVersion in trusted comment (rebuild with Tauri CLI >= 2.13)."
    }
}

$baseUri = Assert-SafeHttpsUri $ApiUrl.TrimEnd('/') 'ApiUrl'
$base = (Format-SafeUri $baseUri).TrimEnd('/')

$repoRoot = Split-Path -Parent $PSScriptRoot

function Resolve-RepoPath([string]$PathValue) {
    if ([IO.Path]::IsPathRooted($PathValue)) {
        return $PathValue
    }
    return Join-Path $repoRoot $PathValue
}

function Read-ProjectVersions {
    $pkg = (Get-Content -LiteralPath (Join-Path $repoRoot 'package.json') -Raw -Encoding UTF8) | ConvertFrom-Json
    $tauriConf = (Get-Content -LiteralPath (Join-Path $repoRoot 'src-tauri\tauri.conf.json') -Raw -Encoding UTF8) | ConvertFrom-Json

    function Read-CargoVersion([string]$RelativePath) {
        $text = Get-Content -LiteralPath (Join-Path $repoRoot $RelativePath) -Raw -Encoding UTF8
        $m = [regex]::Match($text, '(?ms)^\[package\].*?^version\s*=\s*"([^"]+)"')
        if (-not $m.Success) { throw "Could not parse [package].version in $RelativePath" }
        return $m.Groups[1].Value.Trim()
    }

    $gradleText = Get-Content -LiteralPath (Join-Path $repoRoot 'android\app\build.gradle.kts') -Raw -Encoding UTF8
    $vn = [regex]::Match($gradleText, 'versionName\s*=\s*"([^"]+)"')
    $vc = [regex]::Match($gradleText, 'versionCode\s*=\s*(\d+)')
    if (-not $vn.Success -or -not $vc.Success) {
        throw 'Could not parse versionName/versionCode in android/app/build.gradle.kts'
    }

    return [ordered]@{
        'package.json'                = [string]$pkg.version
        'src-tauri/tauri.conf.json'   = [string]$tauriConf.version
        'src-tauri/Cargo.toml'        = Read-CargoVersion 'src-tauri\Cargo.toml'
        'crates/rex-core/Cargo.toml'  = Read-CargoVersion 'crates\rex-core\Cargo.toml'
        'crates/rex-ffi/Cargo.toml'   = Read-CargoVersion 'crates\rex-ffi\Cargo.toml'
        'android/app/build.gradle.kts'= $vn.Groups[1].Value.Trim()
        'android.versionCode'         = [int]$vc.Groups[1].Value
    }
}

$semverPattern = '^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$'
$versions = Read-ProjectVersions
$versionValues = @($versions.Keys | Where-Object { $_ -ne 'android.versionCode' } | ForEach-Object { $versions[$_] })
$uniqueVersions = @($versionValues | Select-Object -Unique)

if (-not $Version) {
    $Version = $versions['package.json']
}
$Version = $Version.Trim()
if ($Version -notmatch $semverPattern) {
    throw "Version '$Version' must be pure SemVer without leading 'v' (e.g. 0.1.0)."
}
if (-not $SkipVersionCheck) {
    if ($uniqueVersions.Count -ne 1 -or $uniqueVersions[0] -ne $Version) {
        $summary = ($versions.Keys | Where-Object { $_ -ne 'android.versionCode' } | ForEach-Object { "  $_ = $($versions[$_])" }) -join "`n"
        throw "Version mismatch detected (target=$Version):`n$summary"
    }
}
Write-Host ("[VERSION] {0} (android versionCode={1}, channel={2}, app={3})" -f $Version, $versions['android.versionCode'], $Channel, $AppName)

if (-not $WindowsArtifact) {
    $WindowsArtifact = "target\release\bundle\nsis\Rex_${Version}_x64-setup.exe"
}

$changelogText = ''
if ($ChangelogFile) {
    $resolvedLog = (Resolve-Path -LiteralPath (Resolve-RepoPath $ChangelogFile)).Path
    $changelogText = [IO.File]::ReadAllText($resolvedLog, [Text.UTF8Encoding]::new($false)).Trim()
} elseif ($Changelog) {
    $changelogText = $Changelog.Trim()
}

# Build per-target upload plans
$plans = @()
foreach ($target in ($Targets | Select-Object -Unique)) {
    switch ($target) {
        'windows' {
            $exePath = Resolve-RepoPath $WindowsArtifact
            if (-not (Test-Path -LiteralPath $exePath -PathType Leaf)) {
                throw "Missing Windows artifact: $exePath (run 'pnpm tauri build --bundles nsis')"
            }
            $sigPath = if ($WindowsSignatureFile) { Resolve-RepoPath $WindowsSignatureFile } else { "$exePath.sig" }
            $hasSig = Test-Path -LiteralPath $sigPath -PathType Leaf
            $effectiveUpdater = $WindowsUpdater
            $sigContent = ''
            if ($effectiveUpdater -eq 'tauri') {
                if (-not $hasSig) {
                    throw "Windows updater is 'tauri' but signature file is missing: $sigPath (ensure TAURI_SIGNING_PRIVATE_KEY is set during build, or pass -WindowsUpdater manual explicitly)"
                }
                $sigContent = [IO.File]::ReadAllText($sigPath, [Text.UTF8Encoding]::new($false)).Trim()
                if ([string]::IsNullOrWhiteSpace($sigContent)) {
                    throw "Signature file is empty: $sigPath"
                }
                Assert-TauriSignatureVersion $sigContent $Version $sigPath
            }
            $plans += [PSCustomObject]@{
                Platform   = 'windows'
                Arch       = 'amd64'
                Updater    = $effectiveUpdater
                FilePath   = (Resolve-Path -LiteralPath $exePath).Path
                UploadName = "Rex_${Version}_x64-setup.exe"
                Signature  = $sigContent
                SigPath    = if ($hasSig) { $sigPath } else { $null }
            }
        }
        'android' {
            $apkPath = Resolve-RepoPath $AndroidMobileApk
            if (-not (Test-Path -LiteralPath $apkPath -PathType Leaf)) {
                throw "Missing Android Mobile APK: $apkPath"
            }
            $plans += [PSCustomObject]@{
                Platform   = 'android'
                Arch       = 'arm64'
                Updater    = 'manual'
                FilePath   = (Resolve-Path -LiteralPath $apkPath).Path
                UploadName = "Rex_${Version}_android-mobile-arm64.apk"
                Signature  = ''
                SigPath    = $null
            }
        }
        'android-tv' {
            $apkPath = Resolve-RepoPath $AndroidTvApk
            if (-not (Test-Path -LiteralPath $apkPath -PathType Leaf)) {
                throw "Missing Android TV APK: $apkPath"
            }
            $plans += [PSCustomObject]@{
                Platform   = 'android-tv'
                Arch       = 'arm64'
                Updater    = 'manual'
                FilePath   = (Resolve-Path -LiteralPath $apkPath).Path
                UploadName = "Rex_${Version}_android-tv-arm64.apk"
                Signature  = ''
                SigPath    = $null
            }
        }
    }
}

$hashedPlans = @()
foreach ($plan in $plans) {
    $info = Get-Item -LiteralPath $plan.FilePath
    $md5 = (Get-FileHash -LiteralPath $plan.FilePath -Algorithm MD5).Hash.ToLowerInvariant()
    $sha256 = (Get-FileHash -LiteralPath $plan.FilePath -Algorithm SHA256).Hash.ToLowerInvariant()
    $hashedPlans += [PSCustomObject]@{
        Platform   = $plan.Platform
        Arch       = $plan.Arch
        Updater    = $plan.Updater
        FilePath   = $plan.FilePath
        UploadName = $plan.UploadName
        Signature  = $plan.Signature
        HasSig     = -not [string]::IsNullOrWhiteSpace($plan.Signature)
        Length     = [int64]$info.Length
        MD5        = $md5
        SHA256     = $sha256
    }
    Write-Host ("[HASH] {0}/{1} ({2}, sig={3}) {4}: size={5} md5={6} sha256={7}" -f $plan.Platform, $plan.Arch, $plan.Updater, (-not [string]::IsNullOrWhiteSpace($plan.Signature)), $plan.UploadName, $info.Length, $md5, $sha256)
}

if ($DryRun) {
    Write-Host '[DRY-RUN] Validation complete; no network requests sent.'
    return
}

$token = $null
if ($TokenFile) {
    $token = (Get-Content -LiteralPath $TokenFile -Raw -Encoding UTF8).Trim()
} elseif ($env:FAYNOSYNC_TOKEN) {
    $token = $env:FAYNOSYNC_TOKEN.Trim()
}
if ([string]::IsNullOrWhiteSpace($token)) {
    throw 'Missing FaynoSync publish token. Set FAYNOSYNC_TOKEN environment variable or pass -TokenFile.'
}

$utf8NoBom = [Text.UTF8Encoding]::new($false)
$contentHeaderNames = @(
    'content-type', 'content-md5', 'content-length', 'content-disposition',
    'content-encoding', 'content-language', 'expires', 'last-modified'
)

$apiHandler = New-Object System.Net.Http.HttpClientHandler
$apiHandler.AllowAutoRedirect = $false
$apiClient = New-Object System.Net.Http.HttpClient($apiHandler)
$apiClient.Timeout = [TimeSpan]::FromMinutes(5)
$apiClient.DefaultRequestHeaders.Authorization = New-Object System.Net.Http.Headers.AuthenticationHeaderValue('Bearer', $token)

$storageHandler = New-Object System.Net.Http.HttpClientHandler
$storageHandler.AllowAutoRedirect = $false
$storageClient = New-Object System.Net.Http.HttpClient($storageHandler)
$storageClient.Timeout = [TimeSpan]::FromMinutes(30)
$storageClient.DefaultRequestHeaders.ExpectContinue = $false

try {
    $isFirst = $true
    foreach ($item in $hashedPlans) {
        $dataObj = [ordered]@{
            app_name = $AppName
            version  = $Version
            channel  = $Channel
            platform = $item.Platform
            arch     = $item.Arch
            updater  = $item.Updater
            publish  = $Publish
            critical = $Critical
        }
        if ($item.HasSig) {
            $dataObj['signature'] = $item.Signature
        }
        if ($isFirst -and $changelogText -ne '') {
            $dataObj['changelog'] = $changelogText
        }
        $isFirst = $false

        $manifestObj = @(
            [ordered]@{
                name   = $item.UploadName
                md5    = $item.MD5
                sha256 = $item.SHA256
                length = $item.Length
            }
        )
        $dataJson = $dataObj | ConvertTo-Json -Compress -Depth 5
        $manifestJson = ConvertTo-Json -InputObject $manifestObj -Compress -Depth 5

        Write-Host ("[INIT] POST {0}/upload/init ({1}/{2} updater={3} sig={4})" -f $base, $item.Platform, $item.Arch, $item.Updater, $item.HasSig)
        $mp = New-Object System.Net.Http.MultipartFormDataContent
        $initResp = $null
        try {
            $mp.Add((New-Object System.Net.Http.StringContent($dataJson, $utf8NoBom)), 'data')
            $mp.Add((New-Object System.Net.Http.StringContent($manifestJson, $utf8NoBom)), 'files')
            try {
                $initResp = $apiClient.PostAsync("$base/upload/init", $mp).GetAwaiter().GetResult()
            } catch {
                throw ("[INIT FAIL] {0}/{1}: {2}" -f $item.Platform, $item.Arch, (Redact-ErrorText $_.Exception.Message))
            }
            $initCode = [int]$initResp.StatusCode
            $initOk = $initResp.IsSuccessStatusCode
            $initBody = $utf8NoBom.GetString($initResp.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult())
        } finally {
            if ($initResp) { $initResp.Dispose() }
            $mp.Dispose()
        }

        if (-not $initOk) {
            throw ("[INIT FAIL] {0}/{1} HTTP {2}: {3}" -f $item.Platform, $item.Arch, $initCode, (Redact-ErrorText $initBody))
        }
        $initJson = $initBody | ConvertFrom-Json
        $uploadId = [string]$initJson.upload_id
        if ([string]::IsNullOrWhiteSpace($uploadId)) {
            throw "upload/init returned empty upload_id for $($item.Platform)/$($item.Arch)"
        }

        $targetInfo = @($initJson.files) | Where-Object { $_.name -eq $item.UploadName } | Select-Object -First 1
        if (-not $targetInfo) {
            throw "No presigned upload target returned for $($item.UploadName)"
        }
        $putUri = Assert-SafeHttpsUri ([string]$targetInfo.url) 'presigned upload'
        $safeDest = Format-SafeUri $putUri
        $method = if ($targetInfo.method) { ([string]$targetInfo.method).ToUpperInvariant() } else { 'PUT' }
        Write-Host ("[PUT] {0} ({1} bytes) -> {2}" -f $item.UploadName, $item.Length, $safeDest)

        $fs = [IO.File]::OpenRead($item.FilePath)
        $req = $null
        $putResp = $null
        try {
            $req = New-Object System.Net.Http.HttpRequestMessage([System.Net.Http.HttpMethod]::new($method), $putUri)
            $sc = New-Object System.Net.Http.StreamContent($fs, 262144)
            $sc.Headers.Clear()
            if ($targetInfo.headers) {
                foreach ($prop in $targetInfo.headers.PSObject.Properties) {
                    $hk = $prop.Name
                    $hv = [string]$prop.Value
                    if ($contentHeaderNames -contains $hk.ToLowerInvariant()) {
                        [void]$sc.Headers.Remove($hk)
                        if (-not $sc.Headers.TryAddWithoutValidation($hk, $hv)) {
                            throw "Failed adding content header $hk"
                        }
                    } else {
                        [void]$req.Headers.Remove($hk)
                        if (-not $req.Headers.TryAddWithoutValidation($hk, $hv)) {
                            throw "Failed adding request header $hk"
                        }
                    }
                }
            }
            if (-not $sc.Headers.Contains('Content-Length')) {
                $sc.Headers.ContentLength = $item.Length
            }
            $req.Content = $sc

            try {
                $putResp = $storageClient.SendAsync($req).GetAwaiter().GetResult()
            } catch {
                throw ("[PUT FAIL] {0} -> {1}: {2}" -f $item.UploadName, $safeDest, (Redact-ErrorText $_.Exception.Message))
            }
            $putCode = [int]$putResp.StatusCode
            $putOk = $putResp.IsSuccessStatusCode
            $putBody = $utf8NoBom.GetString($putResp.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult())
            $etag = if ($putResp.Headers.ETag) { $putResp.Headers.ETag.Tag.Trim('"').ToLowerInvariant() } else { '' }
            if (-not $putOk) {
                throw ("[PUT FAIL] {0} -> {1} HTTP {2}: {3}" -f $item.UploadName, $safeDest, $putCode, (Redact-ErrorText $putBody))
            }
            if ([string]::IsNullOrWhiteSpace($etag)) {
                throw ("[PUT FAIL] Missing ETag header for {0}" -f $item.UploadName)
            }
            if ($etag -ne $item.MD5) {
                throw ("[PUT FAIL] ETag mismatch for {0}: expected={1} got={2}" -f $item.UploadName, $item.MD5, $etag)
            }
            Write-Host ("[PUT OK] {0} HTTP {1} ETag={2}" -f $item.UploadName, $putCode, $etag)
        } finally {
            if ($putResp) { $putResp.Dispose() }
            if ($req) { $req.Dispose() }
            $fs.Dispose()
        }

        $completePayload = (@{ upload_id = $uploadId } | ConvertTo-Json -Compress)
        $completeContent = New-Object System.Net.Http.StringContent($completePayload, $utf8NoBom, 'application/json')
        $compResp = $null
        try {
            try {
                $compResp = $apiClient.PostAsync("$base/upload/complete", $completeContent).GetAwaiter().GetResult()
            } catch {
                throw ("[COMPLETE FAIL] {0}/{1}: {2}" -f $item.Platform, $item.Arch, (Redact-ErrorText $_.Exception.Message))
            }
            $compCode = [int]$compResp.StatusCode
            $compOk = $compResp.IsSuccessStatusCode
            $compBody = $utf8NoBom.GetString($compResp.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult())
        } finally {
            if ($compResp) { $compResp.Dispose() }
            $completeContent.Dispose()
        }
        if (-not $compOk) {
            throw ("[COMPLETE FAIL] {0}/{1} HTTP {2}: {3}" -f $item.Platform, $item.Arch, $compCode, (Redact-ErrorText $compBody))
        }
        Write-Host ("[COMPLETE OK] {0}/{1} HTTP {2}: {3}" -f $item.Platform, $item.Arch, $compCode, (Redact-ErrorText $compBody))
    }

    # Post-publish verification via /search
    $searchUrl = "{0}/search?app_name={1}" -f $base, [Uri]::EscapeDataString($AppName)
    $searchResp = $null
    try {
        $searchResp = $apiClient.GetAsync($searchUrl).GetAwaiter().GetResult()
        $searchCode = [int]$searchResp.StatusCode
        $searchOk = $searchResp.IsSuccessStatusCode
        $searchBody = $utf8NoBom.GetString($searchResp.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult())
    } finally {
        if ($searchResp) { $searchResp.Dispose() }
    }
    if (-not $searchOk) {
        throw ("[VERIFY FAIL] GET /search HTTP {0}: {1}" -f $searchCode, (Redact-ErrorText $searchBody))
    }
    $searchJson = $searchBody | ConvertFrom-Json
    $release = @($searchJson.items) | Where-Object { $_.Version -eq $Version -and $_.Channel -eq $Channel } | Select-Object -First 1
    if (-not $release) {
        throw "[VERIFY FAIL] Version $Version ($Channel) not found in /search?app_name=$AppName"
    }
    if ([bool]$release.Published -ne $Publish) {
        throw ("[VERIFY FAIL] Release Published flag mismatch: expected={0} got={1}" -f $Publish, $release.Published)
    }
    Write-Host ("[VERIFY OK] id={0} app={1} version={2} channel={3} published={4} artifacts={5}" -f $release.ID, $release.AppName, $release.Version, $release.Channel, $release.Published, @($release.Artifacts).Count)

    foreach ($item in $hashedPlans) {
        $art = @($release.Artifacts) | Where-Object { $_.platform -eq $item.Platform -and $_.arch -eq $item.Arch } | Select-Object -First 1
        if (-not $art) {
            throw "[VERIFY FAIL] Missing artifact entry for $($item.Platform)/$($item.Arch)"
        }
        $artUri = Assert-SafeHttpsUri ([string]$art.link) 'artifact link' $baseUri
        $safeArtUrl = Format-SafeUri $artUri
        Write-Host ("[ARTIFACT] {0}/{1} -> {2}" -f $art.platform, $art.arch, $safeArtUrl)
        if ($VerifyDownload) {
            # Never send FAYNOSYNC_TOKEN off-origin if /search returns a direct CDN/CNAME/OSS URL
            $probeClient = if (Test-SameOrigin $artUri $baseUri) { $apiClient } else { $storageClient }
            $initProbeReq = $null
            $redir = $null
            $targetProbeUri = $null
            $directRespCode = 0
            $directCr = ''
            $directEtag = ''
            $directBody = ''
            try {
                $initProbeReq = New-Object System.Net.Http.HttpRequestMessage([System.Net.Http.HttpMethod]::Get, $artUri)
                if ($probeClient -eq $storageClient) {
                    $initProbeReq.Headers.Range = New-Object System.Net.Http.Headers.RangeHeaderValue(0, 1)
                }
                try {
                    $redir = $probeClient.SendAsync($initProbeReq, [System.Net.Http.HttpCompletionOption]::ResponseHeadersRead).GetAwaiter().GetResult()
                } catch {
                    throw ("[DOWNLOAD FAIL] {0}/{1} ({2}): {3}" -f $item.Platform, $item.Arch, $safeArtUrl, (Redact-ErrorText $_.Exception.Message))
                }
                $directRespCode = [int]$redir.StatusCode
                if ($directRespCode -in @(301, 302, 303, 307, 308) -and $redir.Headers.Location) {
                    $targetProbeUri = Assert-SafeHttpsUri ($redir.Headers.Location.OriginalString) 'redirect Location' $artUri
                } else {
                    $directCr = if ($redir.Content.Headers.ContentRange) { $redir.Content.Headers.ContentRange.ToString() } else { '' }
                    $directEtag = if ($redir.Headers.ETag) { $redir.Headers.ETag.Tag.Trim('"').ToLowerInvariant() } else { '' }
                    if ($directRespCode -ge 400) {
                        $directBody = $utf8NoBom.GetString($redir.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult())
                    }
                }
            } finally {
                if ($redir) { $redir.Dispose() }
                if ($initProbeReq) { $initProbeReq.Dispose() }
            }

            $probeCode = $directRespCode
            $cr = $directCr
            $pEtag = $directEtag
            $probeBody = $directBody
            $probeHost = $artUri.Host

            if ($null -ne $targetProbeUri) {
                $safeProbe = Format-SafeUri $targetProbeUri
                $probeHost = $targetProbeUri.Host
                $probe = $null
                $probeResp = $null
                try {
                    $probe = New-Object System.Net.Http.HttpRequestMessage([System.Net.Http.HttpMethod]::Get, $targetProbeUri)
                    $probe.Headers.Range = New-Object System.Net.Http.Headers.RangeHeaderValue(0, 1)
                    try {
                        $probeResp = $storageClient.SendAsync($probe).GetAwaiter().GetResult()
                    } catch {
                        throw ("[DOWNLOAD FAIL] {0}/{1} -> {2}: {3}" -f $item.Platform, $item.Arch, $safeProbe, (Redact-ErrorText $_.Exception.Message))
                    }
                    $cr = if ($probeResp.Content.Headers.ContentRange) { $probeResp.Content.Headers.ContentRange.ToString() } else { '' }
                    $pEtag = if ($probeResp.Headers.ETag) { $probeResp.Headers.ETag.Tag.Trim('"').ToLowerInvariant() } else { '' }
                    $probeCode = [int]$probeResp.StatusCode
                    $probeBody = if ($probeCode -ge 400) { $utf8NoBom.GetString($probeResp.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult()) } else { '' }
                } finally {
                    if ($probeResp) { $probeResp.Dispose() }
                    if ($probe) { $probe.Dispose() }
                }
            }

            if ($probeCode -eq 206) {
                if ($cr -notmatch "/$($item.Length)$") {
                    throw ("[DOWNLOAD FAIL] {0}/{1} Content-Range length mismatch: expected */{2} got '{3}'" -f $item.Platform, $item.Arch, $item.Length, $cr)
                }
                if ($pEtag -and $pEtag -ne $item.MD5) {
                    throw ("[DOWNLOAD FAIL] {0}/{1} ETag mismatch: expected={2} got={3}" -f $item.Platform, $item.Arch, $item.MD5, $pEtag)
                }
                Write-Host ("[DOWNLOAD OK] {0}/{1} host={2} Range={3} ETag={4}" -f $item.Platform, $item.Arch, $probeHost, $cr, $pEtag)
            } elseif ($probeCode -eq 400 -and $probeBody -match 'ApkDownloadForbidden') {
                Write-Warning ("[DOWNLOAD WARN] {0}/{1} host={2} HTTP 400 ApkDownloadForbidden (bind OSS custom CNAME domain); Range={3} ETag={4}" -f $item.Platform, $item.Arch, $probeHost, $cr, $pEtag)
            } else {
                throw ("[DOWNLOAD FAIL] {0}/{1} host={2} HTTP {3} Range={4} ETag={5} {6}" -f $item.Platform, $item.Arch, $probeHost, $probeCode, $cr, $pEtag, (Redact-ErrorText $probeBody))
            }
        }
    }
    Write-Host ("[PORTAL] {0}/" -f $base)
} finally {
    $token = $null
    if ($apiClient) { $apiClient.Dispose() }
    if ($apiHandler) { $apiHandler.Dispose() }
    if ($storageClient) { $storageClient.Dispose() }
    if ($storageHandler) { $storageHandler.Dispose() }
}
