$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Push-Location $Root
try {
    Write-Host "[1/2] Building jyutime_tsf.dll (x86_64)..."
    cargo build --release -p ime-win
    $Dist = Join-Path $Root "dist\windows"
    New-Item -ItemType Directory -Force -Path $Dist | Out-Null
    Copy-Item "target\release\jyutime_tsf.dll" "$Dist\jyutime_tsf.dll" -Force
    Copy-Item "data\jyutime.dat" "$Dist\jyutime.dat" -Force
    Write-Host "[2/2] Done! Artifacts ready in $Dist"
} finally {
    Pop-Location
}
