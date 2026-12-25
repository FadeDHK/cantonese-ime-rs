# Run as Administrator
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
# Support both repo layout (dist\windows\) and flat release zip layout ($PSScriptRoot)
$Dist = if (Test-Path (Join-Path $PSScriptRoot "jyutime_tsf.dll")) {
    $PSScriptRoot
} else {
    Join-Path $Root "dist\windows"
}
$Dll = Join-Path $Dist "jyutime_tsf.dll"
if (-not (Test-Path $Dll)) {
    throw "Missing $Dll. Run build_windows.ps1 first."
}
$InstallDir = "$env:ProgramFiles\JyutIME"
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

# Clean up any previously renamed .old DLLs (best-effort)
Get-ChildItem -Path $InstallDir -Filter "jyutime_tsf.dll.*.old" -ErrorAction SilentlyContinue | ForEach-Object {
    Remove-Item $_.FullName -Force -ErrorAction SilentlyContinue
}

# Copy DLL (rename running DLL to .old if currently loaded by TSF host apps)
$TargetDll = Join-Path $InstallDir "jyutime_tsf.dll"
try {
    Copy-Item $Dll $TargetDll -Force -ErrorAction Stop
} catch {
    if (Test-Path $TargetDll) {
        $Stamp = Get-Date -Format "yyyyMMddHHmmss"
        $BackupDll = "$TargetDll.$Stamp.old"
        Rename-Item -Path $TargetDll -NewName (Split-Path -Leaf $BackupDll) -Force
        Copy-Item $Dll $TargetDll -Force
        Write-Host "Note: Existing DLL was in use and renamed to $(Split-Path -Leaf $BackupDll). Restart apps or sign out/in to load the new DLL everywhere."
    } else {
        throw
    }
}

$TargetDat = Join-Path $InstallDir "jyutime.dat"
try {
    Copy-Item (Join-Path $Dist "jyutime.dat") $TargetDat -Force -ErrorAction Stop
} catch {
    Write-Host "Note: jyutime.dat is currently in use and was skipped (existing dict kept)."
}
$TrayExe = Join-Path $Dist "jyutime-tray.exe"
if (Test-Path $TrayExe) {
    Get-Process -Name "jyutime-tray" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 150
    Copy-Item $TrayExe "$InstallDir\jyutime-tray.exe" -Force
    # Register auto-start in HKLM Run key (matching Inno Setup) and remove stale HKCU entry
    Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "JyutIME" -ErrorAction SilentlyContinue
    $RunKey = "HKLM:\Software\Microsoft\Windows\CurrentVersion\Run"
    if (Test-Path $RunKey) {
        Set-ItemProperty -Path $RunKey -Name "JyutIME" -Value "`"$InstallDir\jyutime-tray.exe`""
    }
}
$SettingsExe = Join-Path $Dist "jyutime-settings.exe"
if (Test-Path $SettingsExe) {
    Get-Process -Name "jyutime-settings" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 150
    Copy-Item $SettingsExe "$InstallDir\jyutime-settings.exe" -Force
    $StartMenu = Join-Path $env:ProgramData "Microsoft\Windows\Start Menu\Programs"
    $ShortcutPath = Join-Path $StartMenu "JyutIME 設定.lnk"
    $WshShell = New-Object -ComObject WScript.Shell
    $Shortcut = $WshShell.CreateShortcut($ShortcutPath)
    $Shortcut.TargetPath = "$InstallDir\jyutime-settings.exe"
    $Shortcut.WorkingDirectory = $InstallDir
    $Shortcut.Description = "JyutIME Windows 11 設定"
    $Shortcut.Save()
}
regsvr32 /s "$InstallDir\jyutime_tsf.dll"
# Clean up unwanted zh-HK US substitute entry if present
Remove-ItemProperty -Path "HKCU:\Keyboard Layout\Substitutes" -Name "00000c04" -ErrorAction SilentlyContinue

# Trigger live deploy reload & refresh ctfmon.exe so Windows TSF updates icons/profiles immediately
$UserDir = Join-Path $env:APPDATA "JyutIME"
New-Item -ItemType Directory -Force -Path $UserDir | Out-Null
Set-Content -Path (Join-Path $UserDir "deploy.stamp") -Value ([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds().ToString()) -Encoding Ascii
$ctf = Get-Process -Name "ctfmon" -ErrorAction SilentlyContinue
if ($ctf) {
    Stop-Process -Name "ctfmon" -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 200
}
Start-Process "$env:WINDIR\System32\ctfmon.exe" -WindowStyle Hidden
if (Test-Path "$InstallDir\jyutime-tray.exe") {
    Start-Process "$InstallDir\jyutime-tray.exe" -WorkingDirectory $InstallDir
}

Write-Host "Installed, registered, and deployed JyutIME at $InstallDir"
Write-Host "Enable via Settings -> Time & language -> Language & region -> Chinese (Traditional, Hong Kong SAR)."
