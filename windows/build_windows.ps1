$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Push-Location $Root
try {
    Write-Host "[1/2] Building jyutime_tsf.dll, jyutime-settings.exe, and jyutime-tray.exe (x86_64)..."
    cargo build --release -p ime-win -p ime-win-settings -p ime-win-tray
    if ($LASTEXITCODE -ne 0) { throw "Windows release build failed with exit code $LASTEXITCODE" }
    $DatSrc = Join-Path $Root "data\jyutime.dat"
    if (-not (Test-Path $DatSrc)) { throw "Missing $DatSrc. Compile jyutime.dat first." }
    $Dist = Join-Path $Root "dist\windows"
    New-Item -ItemType Directory -Force -Path $Dist | Out-Null
    Copy-Item "target\release\jyutime_tsf.dll" "$Dist\jyutime_tsf.dll" -Force
    Copy-Item "target\release\jyutime-settings.exe" "$Dist\jyutime-settings.exe" -Force
    Copy-Item "target\release\jyutime-tray.exe" "$Dist\jyutime-tray.exe" -Force
    Copy-Item $DatSrc "$Dist\jyutime.dat" -Force
    Write-Host "[2/2] Done! Artifacts ready in $Dist"
} finally {
    Pop-Location
}
