# Installs, reinstalls and uninstalls dist\deepbind-setup.exe silently and
# checks the result. Meant for CI: it replaces an existing installation.
# Usage: packaging\windows\test-installer.ps1 [-Exe <the packaged deepbind.exe>]
param([string]$Exe = 'target\release\deepbind.exe')

$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..\..')
$dir = "$env:LOCALAPPDATA\Programs\Deepbind"
$data = "$env:LOCALAPPDATA\Deepbind"
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'Deepbind.lnk'
$desktop = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Deepbind.lnk'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Deepbind'

function Check([string]$What, [bool]$Ok) {
    if (-not $Ok) { throw "FAILED: $What" }
    Write-Host "ok: $What"
}
function Run([string]$Path) { (Start-Process $Path '/S' -Wait -PassThru).ExitCode }
function SameFile { (Get-FileHash "$dir\deepbind.exe").Hash -eq (Get-FileHash $Exe).Hash }

New-Item -ItemType Directory -Force $data | Out-Null
Set-Content "$data\installer-test.txt" 'kept'

Check 'installs' ((Run 'dist\deepbind-setup.exe') -eq 0)
Check 'deepbind.exe is complete' (SameFile)
Check 'Start menu shortcut' (Test-Path $menu)
Check 'desktop shortcut' (Test-Path $desktop)
$target = (New-Object -ComObject WScript.Shell).CreateShortcut($menu).TargetPath
Check 'the shortcut starts deepbind.exe' ($target -eq "$dir\deepbind.exe")
Check 'listed in Installed apps' ((Get-ItemProperty $key).DisplayName -eq 'Deepbind')
Check 'the updater can write there' ($null -ne (New-Item "$dir\deepbind.exe.new" -ItemType File))
Set-Content "$dir\deepbind.exe" 'changed'
Check 'installs over an older version' ((Run 'dist\deepbind-setup.exe') -eq 0 -and (SameFile))

$mutex = New-Object System.Threading.Mutex($false, 'Local\Deepbind.SingleInstance.v1')
Set-Content "$dir\deepbind.exe" 'changed'
Check 'refuses while Deepbind runs' ((Run 'dist\deepbind-setup.exe') -eq 2)
Check 'and changes nothing' (-not (SameFile))
$mutex.Dispose()

# The uninstaller continues in a copy of itself.
Run "$dir\uninstall.exe" | Out-Null
for ($i = 0; $i -lt 50 -and (Test-Path $dir); $i++) { Start-Sleep -Milliseconds 200 }
Check 'the folder is removed' (-not (Test-Path $dir))
Check 'the shortcuts are removed' (-not ((Test-Path $menu) -or (Test-Path $desktop)))
Check 'no longer in Installed apps' (-not (Test-Path $key))
Check 'profiles are kept' (Test-Path "$data\installer-test.txt")
Remove-Item "$data\installer-test.txt"
