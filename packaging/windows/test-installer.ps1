# Installs, upgrades, repairs and uninstalls dist\deepbind-setup.msi silently
# and checks the result. Meant for CI: it replaces an existing installation.
# Usage: packaging\windows\test-installer.ps1 [-Exe <the packaged deepbind.exe>]
param([string]$Exe = 'target\release\deepbind.exe')

$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..\..')
$msi = 'dist\deepbind-setup.msi'
$oldMsi = 'target\installer-test\old.msi'
$log = Join-Path (Get-Location) 'target\installer-test\msi.log'
$dir = "$env:LOCALAPPDATA\Programs\Deepbind"
$data = "$env:LOCALAPPDATA\Deepbind"
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'Deepbind.lnk'
$desktop = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Deepbind.lnk'
$uninstall = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'

function Check([string]$What, [bool]$Ok) {
    if (-not $Ok) {
        if (Test-Path $log) { Get-Content $log | Select-String 'Uninstall|RemoveReg|Error \d|Return value 3|Executing op: (File|Reg|Product)' | Out-Host }
        'HKCU:', 'HKLM:' | ForEach-Object {
            Get-ChildItem "$_\Software\Microsoft\Windows\CurrentVersion\Uninstall" -ErrorAction SilentlyContinue |
                Where-Object { $_.GetValue('DisplayName') -eq 'Deepbind' } | Out-Host
        }
        throw "FAILED: $What"
    }
    Write-Host "ok: $What"
}
function Msi([string]$Action, [string]$Path, [string]$Extra = '') {
    $full = (Resolve-Path $Path).Path
    (Start-Process msiexec.exe "$Action `"$full`" /qn /norestart /l*v `"$log`" $Extra" -Wait -PassThru).ExitCode
}
function SameFile { (Get-FileHash "$dir\deepbind.exe").Hash -eq (Get-FileHash $Exe).Hash }
function Entries {
    @(Get-ChildItem $uninstall -ErrorAction SilentlyContinue |
        Where-Object { $_.GetValue('DisplayName') -eq 'Deepbind' })
}

New-Item -ItemType Directory -Force $data | Out-Null
Set-Content "$data\installer-test.txt" 'kept'
& "$PSScriptRoot\package.ps1" -Exe $Exe -Version 0.0.1 -Out $oldMsi

# What the installer of v1.5.0 (deepbind-setup.exe) left.
New-Item -ItemType Directory -Force $dir | Out-Null
Set-Content "$dir\deepbind.exe" 'v1.5.0'
Set-Content "$dir\uninstall.exe" 'v1.5.0'
Set-Content $menu 'v1.5.0'
New-Item "$uninstall\Deepbind" -Force | Out-Null
Set-ItemProperty "$uninstall\Deepbind" DisplayName 'Deepbind'

Check 'installs over v1.5.0' ((Msi '/i' $oldMsi) -eq 0)
Check 'deepbind.exe is complete' (SameFile)
Check 'the old uninstaller is removed' (-not (Test-Path "$dir\uninstall.exe"))
Check 'Start menu shortcut' (Test-Path $menu)
Check 'desktop shortcut' (Test-Path $desktop)
$target = (New-Object -ComObject WScript.Shell).CreateShortcut($menu).TargetPath
Check 'the shortcut starts deepbind.exe' ($target -eq "$dir\deepbind.exe")
Check 'listed once in Installed apps' (@(Entries).Count -eq 1)
Check 'the updater can write there' ($null -ne (New-Item "$dir\deepbind.exe.new" -ItemType File))

# An automatic update leaves a file with a higher version than the package's.
Copy-Item "$env:SystemRoot\System32\PING.EXE" "$dir\deepbind.exe" -Force
Check 'upgrades' ((Msi '/i' $msi) -eq 0)
Check 'the upgrade writes deepbind.exe' (SameFile)
Check 'still listed once' (@(Entries).Count -eq 1)
Remove-Item "$dir\deepbind.exe"
Check 'repairs' ((Msi '/fa' $msi) -eq 0 -and (SameFile))

# Any program with this name counts as Deepbind.
$fake = 'target\installer-test\deepbind.exe'
Copy-Item "$env:SystemRoot\System32\PING.EXE" $fake -Force
$running = Start-Process $fake '-n 600 127.0.0.1' -PassThru -WindowStyle Hidden
Start-Sleep -Seconds 1
Check 'the test program runs' (-not $running.HasExited)
Check 'refuses to install while Deepbind runs' ((Msi '/i' $oldMsi) -eq 1603)
Check 'refuses to uninstall while Deepbind runs' ((Msi '/x' $msi) -eq 1603)
Check 'and changes nothing' ((SameFile) -and (Test-Path $menu) -and @(Entries).Count -eq 1)
Check 'and does not close it' (-not $running.HasExited)
$running.Kill()
$running.WaitForExit()

New-Item "$dir\deepbind.exe.old" -ItemType File -Force | Out-Null
New-Item "$dir\deepbind.exe.new" -ItemType File -Force | Out-Null
Check 'uninstalls' ((Msi '/x' $msi) -eq 0)
Check 'the folder is removed' (-not (Test-Path $dir))
Check 'the shortcuts are removed' (-not ((Test-Path $menu) -or (Test-Path $desktop)))
Check 'no longer in Installed apps' (@(Entries).Count -eq 0)

Check 'installs without the desktop shortcut' ((Msi '/i' $msi 'DESKTOPSHORTCUT=0') -eq 0 -and
    (SameFile) -and -not (Test-Path $desktop))
Check 'uninstalls again' ((Msi '/x' $msi) -eq 0 -and -not (Test-Path $dir))
Check 'profiles are kept' (Test-Path "$data\installer-test.txt")
Remove-Item "$data\installer-test.txt"
