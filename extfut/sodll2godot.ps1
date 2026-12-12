<#
.SYNOPSIS
    Builds the extension library and puts it where Godot looks for it.
    The native Windows counterpart of sodll2godot.sh, for those without WSL.

.EXAMPLE
    ./sodll2godot.ps1 -w        Windows .dll
    ./sodll2godot.ps1 -a        Android, arm64 (phones)
    ./sodll2godot.ps1 -e        Android, x86_64 (the emulator)
    ./sodll2godot.ps1 -w -r     any of the above as a release build

.NOTES
    Android needs the NDK (29 currently), cargo-ndk (cargo install cargo-ndk)
    and the Rust targets (rustup target add aarch64-linux-android
    x86_64-linux-android). The NDK is taken from ANDROID_NDK_HOME, failing that
    from .cargo/config.toml, failing that from the Android SDK.

    There is no -l: a Linux library is built on Linux, with sodll2godot.sh.
#>
param(
    [Alias('w')] [switch] $Windows,
    [Alias('a')] [switch] $Android,
    [Alias('e')] [switch] $Emulator,
    [Alias('r')] [switch] $Release
)

$LibName = 'extfut'

$ErrorActionPreference = 'Stop'

if (-not ($Windows -or $Android -or $Emulator)) {
    Write-Host "Nothing to do. Provide at least one of '-w', '-a' and/or '-e'."
    exit 1
}

$crate = $PSScriptRoot
$binDir = Join-Path $crate '../godot/bin'
$mode = if ($Release) { 'release' } else { 'debug' }
$releaseFlag = @(if ($Release) { '--release' })

function Invoke-Cargo {
    & cargo @args
    if ($LASTEXITCODE -ne 0) {
        throw "cargo $args failed with exit code $LASTEXITCODE."
    }
}

function Copy-Library([string] $from, [string] $intoDir) {
    New-Item -ItemType Directory -Force $intoDir | Out-Null
    try {
        Copy-Item -Force $from $intoDir
    } catch {
        throw "Could not copy the library into $intoDir (is Godot still running?): $_"
    }
}

# Where the NDK is, for cargo-ndk, which does not read .cargo/config.toml.
function Find-Ndk {
    if ($env:ANDROID_NDK_HOME) {
        return $env:ANDROID_NDK_HOME
    }
    $config = Join-Path $crate '../.cargo/config.toml'
    if (Test-Path $config) {
        $line = Select-String -Path $config -Pattern '^\s*ANDROID_NDK_HOME\s*=\s*"(.*)"' |
            Select-Object -First 1
        if ($line) {
            $path = $line.Matches[0].Groups[1].Value
            # A path meant for another system is of no use here.
            if (Test-Path $path) {
                return $path
            }
        }
    }
    $sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { Join-Path $env:LOCALAPPDATA 'Android/Sdk' }
    $newest = Get-ChildItem (Join-Path $sdk 'ndk') -Directory -ErrorAction SilentlyContinue |
        Sort-Object { [version]($_.Name -replace '-.*$') } |
        Select-Object -Last 1
    if ($newest) {
        return $newest.FullName
    }
    throw 'No Android NDK found. Install one and set ANDROID_NDK_HOME to it.'
}

function Build-Android([string] $target, [string] $abiDir, [string] $targetDir) {
    Invoke-Cargo ndk -t $target build @releaseFlag
    Copy-Library (Join-Path $targetDir "$target/$mode/lib$LibName.so") (Join-Path $binDir $abiDir)
}

Push-Location $crate
try {
    $metadata = Invoke-Cargo metadata --format-version=1 | ConvertFrom-Json
    $targetDir = $metadata.target_directory

    if ($Windows) {
        Write-Host '« Win64 »'
        # For this machine's own toolchain, which is usually MSVC.
        Invoke-Cargo build @releaseFlag
        Copy-Library (Join-Path $targetDir "$mode/$LibName.dll") $binDir
    }

    if ($Android -or $Emulator) {
        if (-not (Get-Command cargo-ndk -ErrorAction SilentlyContinue)) {
            throw 'cargo-ndk is missing: cargo install cargo-ndk'
        }
        $env:ANDROID_NDK_HOME = Find-Ndk
    }

    if ($Android) {
        Write-Host '« Droid 64-bit »'
        Build-Android 'aarch64-linux-android' 'aarch64' $targetDir
    }

    if ($Emulator) {
        Write-Host '« Droid emulator (x86_64) »'
        Build-Android 'x86_64-linux-android' 'x86_64' $targetDir
    }
} finally {
    Pop-Location
}
