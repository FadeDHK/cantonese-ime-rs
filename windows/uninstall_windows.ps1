# Run as Administrator
$ErrorActionPreference = "Stop"
$InstallDir = "$env:ProgramFiles\JyutIME"
$Dll = "$InstallDir\jyutime_tsf.dll"
if (Test-Path $Dll) {
    regsvr32 /u /s $Dll
}
if (Test-Path $InstallDir) {
    Remove-Item -Recurse -Force $InstallDir
}
Write-Host "Uninstalled JyutIME."
