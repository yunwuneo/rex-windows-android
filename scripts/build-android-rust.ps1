[CmdletBinding()]
param(
    [ValidateSet('debug', 'release')]
    [string]$Profile = 'debug'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$sdk = $env:ANDROID_HOME
if (-not $sdk) { $sdk = $env:ANDROID_SDK_ROOT }
if (-not $sdk) { $sdk = Join-Path $env:LOCALAPPDATA 'Android\Sdk' }
$ndk = Join-Path $sdk 'ndk\27.2.12479018'
$llvm = Join-Path $ndk 'toolchains\llvm\prebuilt\windows-x86_64'
$sysroot = Join-Path $llvm 'sysroot'
$resourceDir = Join-Path $llvm 'lib\clang\18'
$readelf = Join-Path $llvm 'bin\llvm-readelf.exe'
$strip = Join-Path $llvm 'bin\llvm-strip.exe'
$clang = $env:LIBCLANG_PATH
if (-not $clang) { $clang = 'C:\Program Files\LLVM\bin' }
if (-not (Test-Path -LiteralPath (Join-Path $clang 'libclang.dll') -PathType Leaf)) {
    throw "Set LIBCLANG_PATH to a host LLVM directory containing libclang.dll. Checked $clang"
}
if (-not (Test-Path -LiteralPath $readelf -PathType Leaf)) {
    throw "Android NDK 27.2.12479018 is required under $sdk\ndk"
}
if (-not (Get-Command cargo-ndk -ErrorAction SilentlyContinue)) {
    throw 'cargo-ndk is required. Install it with cargo install cargo-ndk --locked.'
}

function Invoke-CheckedCargo {
    & cargo @args
    if ($LASTEXITCODE -ne 0) { throw "cargo $($args -join ' ') failed with exit code $LASTEXITCODE" }
}

function Set-StructuredErrorMessage([string]$BindingPath) {
    # UniFFI 0.29 emits a second message property for this rich error. Use its
    # existing wire field as Throwable.message so all four fields stay intact.
    $source = [IO.File]::ReadAllText($BindingPath)
    $errorType = [regex]'(?s)(sealed class RexFfiException\b.*?)(?=\s+companion object ErrorHandler)'
    $match = $errorType.Match($source)
    $wireField = [regex]'(?m)^([ \t]+)val `message`: kotlin\.String,'
    $accessor = [regex]'(?m)^[ \t]+override val message\r?\n[ \t]+get\(\) = [^\r\n]*\r?\n'
    if (-not $match.Success -or $wireField.Matches($match.Value).Count -ne 1 -or $accessor.Matches($match.Value).Count -ne 1) {
        throw "Unexpected RexFfiException template in $BindingPath"
    }
    $fixed = $wireField.Replace($accessor.Replace($match.Value, ''), '$1override val `message`: kotlin.String,')
    $source = $source.Substring(0, $match.Index) + $fixed + $source.Substring($match.Index + $match.Length)
    [IO.File]::WriteAllText($BindingPath, $source, [Text.UTF8Encoding]::new($false))
}

$native = Join-Path $root 'android\core\native\src'
$jnis = Join-Path (Join-Path $native $Profile) 'jniLibs'
$kotlin = Join-Path $native 'main\kotlin'
$profileArgs = @()
if ($Profile -eq 'release') { $profileArgs = @('--release') }
$envNames = @('ANDROID_HOME', 'ANDROID_NDK_HOME', 'LIBCLANG_PATH', 'RUSTFLAGS', 'CARGO_ENCODED_RUSTFLAGS',
    'BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android', 'BINDGEN_EXTRA_CLANG_ARGS_x86_64_linux_android',
    'BINDGEN_EXTRA_CLANG_ARGS_aarch64-linux-android', 'BINDGEN_EXTRA_CLANG_ARGS_x86_64-linux-android')
$saved = @{}
foreach ($name in $envNames) { $saved[$name] = [Environment]::GetEnvironmentVariable($name, 'Process') }

Push-Location -LiteralPath $root
try {
    $env:ANDROID_HOME = $sdk
    $env:ANDROID_NDK_HOME = $ndk
    $env:LIBCLANG_PATH = $clang
    $commonClangArgs = '--sysroot="' + $sysroot.Replace('\', '/') + '" -resource-dir="' + $resourceDir.Replace('\', '/') + '"'
    $env:BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android = '--target=aarch64-linux-android26 ' + $commonClangArgs
    $env:BINDGEN_EXTRA_CLANG_ARGS_x86_64_linux_android = '--target=x86_64-linux-android26 ' + $commonClangArgs
    # cargo-ndk sets the underscore variants itself. Bindgen checks these names first.
    [Environment]::SetEnvironmentVariable('BINDGEN_EXTRA_CLANG_ARGS_aarch64-linux-android', $env:BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android)
    [Environment]::SetEnvironmentVariable('BINDGEN_EXTRA_CLANG_ARGS_x86_64-linux-android', $env:BINDGEN_EXTRA_CLANG_ARGS_x86_64_linux_android)
    if ($env:CARGO_ENCODED_RUSTFLAGS) {
        $separator = [string][char]31
        $env:CARGO_ENCODED_RUSTFLAGS += $separator + '-C' + $separator + 'link-arg=-Wl,-z,max-page-size=16384'
    } else {
        $env:RUSTFLAGS = "$env:RUSTFLAGS -C link-arg=-Wl,-z,max-page-size=16384".Trim()
    }
    Invoke-CheckedCargo ndk -t arm64-v8a -t x86_64 --platform 26 -o $jnis build --locked -p rex-ffi @profileArgs

    $env:RUSTFLAGS = $saved['RUSTFLAGS']
    $env:CARGO_ENCODED_RUSTFLAGS = $saved['CARGO_ENCODED_RUSTFLAGS']
    $source = Join-Path $jnis 'arm64-v8a\librex_ffi.so'
    $config = Join-Path $root 'crates\rex-ffi\uniffi.toml'
    $generated = Join-Path ([IO.Path]::GetTempPath()) ("rex-android-bindings-" + [Guid]::NewGuid())
    try {
        Invoke-CheckedCargo run --locked -p rex-ffi --features bindgen --bin uniffi-bindgen -- generate --library $source --language kotlin --out-dir $generated --config $config --no-format
        $relativeBinding = 'uniffi\rex_ffi\rex_ffi.kt'
        $binding = Join-Path $generated $relativeBinding
        if (-not (Test-Path -LiteralPath $binding -PathType Leaf)) {
            throw 'UniFFI did not generate Kotlin bindings. Check that the source ELF retains its symbol table.'
        }
        Set-StructuredErrorMessage $binding
        $destination = Join-Path $kotlin $relativeBinding
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $destination) | Out-Null
        Copy-Item -LiteralPath $binding -Destination $destination -Force
    } finally {
        # The build only creates this one binding under its unique staging directory.
        if ($binding -and (Test-Path -LiteralPath $binding)) { Remove-Item -LiteralPath $binding }
        foreach ($directory in @((Join-Path $generated 'uniffi\rex_ffi'), (Join-Path $generated 'uniffi'), $generated)) {
            if ((Test-Path -LiteralPath $directory) -and -not (Get-ChildItem -LiteralPath $directory -Force)) {
                Remove-Item -LiteralPath $directory
            }
        }
    }

    foreach ($abi in @('arm64-v8a', 'x86_64')) {
        $library = Join-Path (Join-Path $jnis $abi) 'librex_ffi.so'
        # Cargo retains the original library in target/. Only strip the Gradle copy.
        $stripFlag = if ($Profile -eq 'release') { '--strip-all' } else { '--strip-debug' }
        & $strip $stripFlag $library
        if ($LASTEXITCODE -ne 0) { throw "llvm-strip failed for $library" }
        $headers = & $readelf -lW $library
        if ($LASTEXITCODE -ne 0) { throw "llvm-readelf failed for $library" }
        $loadSegments = @($headers | Where-Object { $_ -match '^\s*LOAD\s+' })
        if (-not $loadSegments.Count -or @($loadSegments | Where-Object { $_ -notmatch '\s0x4000\s*$' }).Count) {
            throw "Expected 0x4000 alignment for every PT_LOAD segment in $library"
        }
        $digest = (Get-FileHash -LiteralPath $library -Algorithm SHA256).Hash
        $size = (Get-Item -LiteralPath $library).Length
        Write-Host "$abi PT_LOAD 0x4000 ($($loadSegments.Count) segments), $size bytes, SHA-256 $digest"
    }
} finally {
    foreach ($name in $envNames) { [Environment]::SetEnvironmentVariable($name, $saved[$name], 'Process') }
    Pop-Location
}
