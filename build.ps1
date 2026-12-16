# Deepbind build script: formatting check, lints, tests and the release build.
# Usage (PowerShell, from this folder):   .\build.ps1
# Skip the checks and only build:          .\build.ps1 -ReleaseOnly
param([switch]$ReleaseOnly)

$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

# Rust (rustup) and, for the GNU toolchain, MinGW-w64 (WinLibs) must be on PATH.
$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if (Test-Path $cargoBin) { $env:PATH = "$cargoBin;$env:PATH" }
$winlibs = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Directory -Filter 'BrechtSanders.WinLibs*' -ErrorAction SilentlyContinue |
    ForEach-Object { Join-Path $_.FullName 'mingw64\bin' } |
    Where-Object { Test-Path $_ } |
    Select-Object -First 1
if ($winlibs) { $env:PATH = "$winlibs;$env:PATH" }

# Keep local folder names (such as the Windows user name) out of the exe's embedded source paths.
$env:RUSTFLAGS = "--remap-path-prefix=$PSScriptRoot=deepbind --remap-path-prefix=$env:USERPROFILE=~"

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'cargo was not found. Install Rust from https://rustup.rs and open a new PowerShell window.'
}

function Invoke-Step([string]$Name, [scriptblock]$Command) {
    Write-Host "==> $Name" -ForegroundColor Cyan
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "$Name failed (exit code $LASTEXITCODE)." }
}

if (-not $ReleaseOnly) {
    Invoke-Step 'cargo fmt --check' { cargo fmt --check }
    Invoke-Step 'cargo clippy --all-targets -- -D warnings' { cargo clippy --all-targets -- -D warnings }
    Invoke-Step 'cargo test' { cargo test }
}
Invoke-Step 'cargo build --release' { cargo build --release }

$exe = Join-Path $PSScriptRoot 'target\release\deepbind.exe'
Write-Host ''
Write-Host "Done: $exe" -ForegroundColor Green
