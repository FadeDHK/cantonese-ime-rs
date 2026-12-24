# Run as Administrator
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$Dist = Join-Path $Root "dist\windows"
$Dll = Join-Path $Dist "jyutime_tsf.dll"
if (-not (Test-Path $Dll)) {
    throw "Missing $Dll. Run build_windows.ps1 first."
}
$InstallDir = "$env:ProgramFiles\JyutIME"
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item $Dll "$InstallDir\jyutime_tsf.dll" -Force
Copy-Item (Join-Path $Dist "jyutime.dat") "$InstallDir\jyutime.dat" -Force
regsvr32 /s "$InstallDir\jyutime_tsf.dll"
Write-Host "Installed and registered JyutIME at $InstallDir"
Write-Host "Enable via Settings -> Time & language -> Language & region -> Chinese (Traditional, Hong Kong SAR)."
