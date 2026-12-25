# Weasel-style Deploy for JyutIME (no logout required)
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$Dist = if (Test-Path (Join-Path $PSScriptRoot "jyutime_tsf.dll")) {
    $PSScriptRoot
} else {
    Join-Path $Root "dist\windows"
}

$UserDir = Join-Path $env:APPDATA "JyutIME"
New-Item -ItemType Directory -Force -Path $UserDir | Out-Null

# 1. If running elevated and dist DLL exists, hot-swap binaries + re-register COM
$IsAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$InstallScript = Join-Path $PSScriptRoot "install_windows.ps1"
if ($IsAdmin -and (Test-Path $InstallScript) -and (Test-Path (Join-Path $Dist "jyutime_tsf.dll"))) {
    & $InstallScript
}

# 2. Bump deploy.stamp so every running app hot-reloads jyutime.dat, config.json, and custom_words.json
$StampFile = Join-Path $UserDir "deploy.stamp"
Set-Content -Path $StampFile -Value ([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds().ToString()) -Encoding Ascii

# 3. Restart ctfmon.exe so Windows TSF refreshes langbar icons and profiles immediately
$ctf = Get-Process -Name "ctfmon" -ErrorAction SilentlyContinue
if ($ctf) {
    Stop-Process -Name "ctfmon" -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 250
}
Start-Process "$env:WINDIR\System32\ctfmon.exe" -WindowStyle Hidden

Write-Host "JyutIME deployed successfully (no logout required)."
