# Builds dist\deepbind-setup.exe from a built deepbind.exe. Needs NSIS 3
# (winget install NSIS.NSIS).
# Usage: packaging\windows\package.ps1 [-Exe <path>]
param([string]$Exe = 'target\release\deepbind.exe')

$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..\..')

$makensis = @(
    (Get-Command makensis -ErrorAction SilentlyContinue).Source
    "${env:ProgramFiles(x86)}\NSIS\makensis.exe"
    "$env:ProgramFiles\NSIS\makensis.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $makensis) { throw 'NSIS was not found. Install it with: winget install NSIS.NSIS' }

if ((Get-Content Cargo.toml -Raw) -notmatch '(?m)^version = "(\d+\.\d+\.\d+)"') {
    throw 'No version in Cargo.toml.'
}
$version = $Matches[1]
# build.rs writes the icon to its OUT_DIR under target\.
$icon = Get-ChildItem target -Recurse -Filter deepbind.ico |
    Where-Object { $_.FullName -match '[\\/]release[\\/]build[\\/]deepbind' } |
    Sort-Object LastWriteTime | Select-Object -Last 1
if (-not $icon) { throw 'deepbind.ico was not found; build the release first.' }

New-Item -ItemType Directory -Force dist | Out-Null
$out = Join-Path (Get-Location) 'dist\deepbind-setup.exe'
& $makensis -V2 -WX "-DVERSION=$version" "-DEXE=$((Resolve-Path $Exe).Path)" `
    "-DICON=$($icon.FullName)" "-DOUT=$out" packaging\windows\installer.nsi
if ($LASTEXITCODE -ne 0) { throw "makensis failed (exit code $LASTEXITCODE)." }
Write-Host "Done: $out"
