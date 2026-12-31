# Builds dist\deepbind-setup.msi from a built deepbind.exe. Needs the .NET SDK
# (winget install Microsoft.DotNet.SDK.8), which downloads WiX into target\wix.
# Usage: packaging\windows\package.ps1 [-Exe <path>] [-Version <x.y.z>] [-Out <path>]
param(
    [string]$Exe = 'target\release\deepbind.exe',
    [string]$Version,
    [string]$Out = 'dist\deepbind-setup.msi'
)

$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..\..')
$wixVersion = '5.0.2'

if (-not $Version) {
    if ((Get-Content Cargo.toml -Raw) -notmatch '(?m)^version = "(\d+\.\d+\.\d+)"') {
        throw 'No version in Cargo.toml.'
    }
    $Version = $Matches[1]
}
# build.rs writes the icon to its OUT_DIR under target\.
$icon = Get-ChildItem target -Recurse -Filter deepbind.ico |
    Where-Object { $_.FullName -match '[\\/]release[\\/]build[\\/]deepbind' } |
    Sort-Object LastWriteTime | Select-Object -Last 1
if (-not $icon) { throw 'deepbind.ico was not found; build the release first.' }

$tools = Join-Path (Get-Location) 'target\wix'
$wix = "$tools\wix.exe"
if (-not (Test-Path $wix)) {
    dotnet tool install wix --version $wixVersion --tool-path $tools
    if ($LASTEXITCODE -ne 0) { throw 'WiX could not be installed. The .NET SDK is needed.' }
}
foreach ($extension in 'UI', 'Util') {
    & $wix extension add -g "WixToolset.$extension.wixext/$wixVersion"
    if ($LASTEXITCODE -ne 0) { throw "The WiX extension $extension could not be installed." }
}

$exePath = (Resolve-Path $Exe).Path
$outPath = Join-Path (Get-Location) $Out
New-Item -ItemType Directory -Force (Split-Path $outPath) | Out-Null
# The bitmaps are named relative to installer.wxs.
Push-Location $PSScriptRoot
try {
    & $wix build -arch x64 -ext WixToolset.UI.wixext -ext WixToolset.Util.wixext `
        -d "Version=$Version" -d "Exe=$exePath" -d "Icon=$($icon.FullName)" `
        -pdbtype none -o $outPath installer.wxs
    if ($LASTEXITCODE -ne 0) { throw "wix build failed (exit code $LASTEXITCODE)." }
} finally {
    Pop-Location
}
Write-Host "Done: $outPath"
