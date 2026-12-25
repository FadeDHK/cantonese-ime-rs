# Run as Administrator
$ErrorActionPreference = "Stop"
Get-Process -Name "jyutime-tray" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Get-Process -Name "jyutime-settings" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Remove-ItemProperty -Path "HKLM:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "JyutIME" -ErrorAction SilentlyContinue
Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "JyutIME" -ErrorAction SilentlyContinue
$InstallDir = "$env:ProgramFiles\JyutIME"
$Dll = "$InstallDir\jyutime_tsf.dll"
if (Test-Path $Dll) {
    regsvr32 /u /s $Dll
}
if (Test-Path $InstallDir) {
    Remove-Item -Recurse -Force $InstallDir -ErrorAction SilentlyContinue
}
$StartMenu = Join-Path $env:ProgramData "Microsoft\Windows\Start Menu\Programs\JyutIME 設定.lnk"
if (Test-Path $StartMenu) {
    Remove-Item $StartMenu -Force -ErrorAction SilentlyContinue
}
Write-Host "Uninstalled JyutIME."
