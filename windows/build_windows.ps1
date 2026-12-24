$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Push-Location $Root
try {
    Write-Host "[1/4] Building jyutime_tsf.dll (x86_64)..."
    cargo build --release -p ime-win
    if ($LASTEXITCODE -ne 0) { throw "ime-win build failed with exit code $LASTEXITCODE" }
    Write-Host "[2/4] Building jyutime-settings.exe (Windows 11 GUI)..."
    cargo build --release -p ime-win-settings
    if ($LASTEXITCODE -ne 0) { throw "ime-win-settings build failed with exit code $LASTEXITCODE" }
    Write-Host "[3/4] Building jyutime-tray.exe (Windows 11 Tray Icon)..."
    cargo build --release -p ime-win-tray
    if ($LASTEXITCODE -ne 0) { throw "ime-win-tray build failed with exit code $LASTEXITCODE" }
    $Dist = Join-Path $Root "dist\windows"
    New-Item -ItemType Directory -Force -Path $Dist | Out-Null
    Copy-Item "target\release\jyutime_tsf.dll" "$Dist\jyutime_tsf.dll" -Force
    Copy-Item "target\release\jyutime-settings.exe" "$Dist\jyutime-settings.exe" -Force
    Copy-Item "target\release\jyutime-tray.exe" "$Dist\jyutime-tray.exe" -Force
    Copy-Item "data\jyutime.dat" "$Dist\jyutime.dat" -Force
    Write-Host "[4/4] Done! Artifacts ready in $Dist"
} finally {
    Pop-Location
}
