[CmdletBinding()]
param([string[]]$Apk, [string]$MpvAar)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

if (-not $MpvAar) {
    $gradleCache = $env:GRADLE_USER_HOME
    if (-not $gradleCache) { $gradleCache = Join-Path $env:USERPROFILE '.gradle' }
    $aarDirectory = Join-Path $gradleCache 'caches/modules-2/files-2.1/io.github.abdallahmehiz/mpv-android-lib-android/0.2.2'
    $MpvAar = Get-ChildItem -LiteralPath $aarDirectory -Filter '*.aar' -Recurse |
        Select-Object -First 1 -ExpandProperty FullName
}
if (-not $MpvAar) { throw 'Build the Android project or pass the mpv Android AAR using -MpvAar.' }
$sha = '4436E94ED57BF67406C5442569AC513A0E3EFC1BB99B71260D7B33D780BE8044'
if ((Get-FileHash -LiteralPath $MpvAar -Algorithm SHA256).Hash -ne $sha) {
    throw 'mpv-android-lib-android:0.2.2 checksum mismatch.'
}

function Test-Elf64([IO.Compression.ZipArchiveEntry]$Entry) {
    $source = [IO.BinaryReader]::new($Entry.Open())
    try { $bytes = $source.ReadBytes(4096) } finally { $source.Dispose() }
    $elf = [IO.BinaryReader]::new([IO.MemoryStream]::new($bytes))
    try {
        if ($elf.ReadUInt32() -ne 0x464C457F -or $elf.ReadByte() -ne 2 -or $elf.ReadByte() -ne 1) {
            throw "Expected a little-endian ELF64 library in $($Entry.FullName)"
        }
        $elf.BaseStream.Position = 32
        $tableOffset = $elf.ReadUInt64()
        $elf.BaseStream.Position = 54
        $stride = $elf.ReadUInt16()
        $count = $elf.ReadUInt16()
        $loads = 0
        for ($n = 0; $n -lt $count; $n++) {
            $start = $tableOffset + $stride * $n
            $elf.BaseStream.Position = $start
            if ($elf.ReadUInt32() -eq 1) {
                $loads++
                $elf.BaseStream.Position = $start + 48
                if ($elf.ReadUInt64() -lt 16384) {
                    throw "A PT_LOAD segment lacks 16 KB alignment in $($Entry.FullName)"
                }
            }
        }
        if ($loads -eq 0) { throw "No PT_LOAD segment in $($Entry.FullName)" }
    } finally {
        $elf.Dispose()
    }
}

function Test-Archive([string]$Path, [string[]]$Prefixes) {
    $archive = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $Path).Path)
    try {
        foreach ($prefix in $Prefixes) {
            $libraries = @($archive.Entries | Where-Object { $_.FullName -like "$prefix/*.so" })
            if (-not $libraries.Count) { throw "No native libraries in $Path under $prefix" }
            $libraries | ForEach-Object { Test-Elf64 $_ }
            Write-Host "$Path contains $($libraries.Count) aligned libraries under $prefix"
        }
    } finally {
        $archive.Dispose()
    }
}

Test-Archive $MpvAar @('jni/arm64-v8a', 'jni/x86_64')
foreach ($file in $Apk) {
    Test-Archive $file @('lib')
    $zipalign = Join-Path $env:ANDROID_HOME 'build-tools/35.0.0/zipalign.exe'
    & $zipalign -c -P 16 4 (Resolve-Path -LiteralPath $file).Path
    if ($LASTEXITCODE) { throw "APK alignment check failed for $file" }
}
