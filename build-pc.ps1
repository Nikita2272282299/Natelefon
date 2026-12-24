<#
.SYNOPSIS
    Сборка десктоп-версии Natelefon PC (Windows x64) с общим Rust-ядром и sing-box.exe.
#>
param(
    [string]$SingBoxVersion = "1.14.11"
)

$ErrorActionPreference = "Stop"
$Root = $PSScriptRoot
$DistDir = Join-Path $Root "dist\pc"
$ThirdParty = Join-Path $Root "third_party"

$cargoHome = [System.Environment]::GetEnvironmentVariable("CARGO_HOME", "Process")
if (-not $cargoHome) { $cargoHome = [System.Environment]::GetEnvironmentVariable("CARGO_HOME", "User") }
if (-not $cargoHome -and (Test-Path "D:\dev\cargo")) { $cargoHome = "D:\dev\cargo" }
if ($cargoHome) { $env:CARGO_HOME = $cargoHome }

$rustupHome = [System.Environment]::GetEnvironmentVariable("RUSTUP_HOME", "Process")
if (-not $rustupHome) { $rustupHome = [System.Environment]::GetEnvironmentVariable("RUSTUP_HOME", "User") }
if (-not $rustupHome -and (Test-Path "D:\dev\rustup")) { $rustupHome = "D:\dev\rustup" }
if ($rustupHome) { $env:RUSTUP_HOME = $rustupHome }

$extraPaths = @("$env:CARGO_HOME\bin", "D:\dev\mingw64\bin") | Where-Object { Test-Path $_ }
$env:PATH = (($extraPaths -join ';') + ';' + $env:PATH)

New-Item -ItemType Directory -Force -Path $DistDir, $ThirdParty | Out-Null

# 1. Build natelefon-pc.exe
Write-Host "[1/3] Building natelefon-pc.exe (Rust release)..." -ForegroundColor Cyan
Push-Location (Join-Path $Root "pc_app")
try {
    & cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed for pc_app" }
} finally {
    Pop-Location
}
Copy-Item -Force (Join-Path $Root "pc_app\target\release\natelefon-pc.exe") (Join-Path $DistDir "natelefon-pc.exe")

# 2. Ensure sing-box.exe
Write-Host "[2/3] Bundling sing-box v$SingBoxVersion..." -ForegroundColor Cyan
$sbZip = Join-Path $ThirdParty "sing-box-$SingBoxVersion-windows-amd64.zip"
if (-not (Test-Path $sbZip)) {
    $url = "https://github.com/SagerNet/sing-box/releases/download/v$SingBoxVersion/sing-box-$SingBoxVersion-windows-amd64.zip"
    & curl.exe -fL --retry 3 -sS -o $sbZip $url
    if ($LASTEXITCODE -ne 0) { throw "Не удалось скачать $url" }
}
$sbExtract = Join-Path $ThirdParty "_sb_win"
if (-not (Test-Path $sbExtract)) {
    & "C:\Program Files\7-Zip\7z.exe" x -y -o"$sbExtract" $sbZip | Out-Null
}
$sbExe = Get-ChildItem -Path $sbExtract -Recurse -Filter "sing-box.exe" -File | Select-Object -First 1
if (-not $sbExe) { throw "sing-box.exe не найден в $sbExtract" }
Copy-Item -Force $sbExe.FullName (Join-Path $DistDir "sing-box.exe")

# 3. Copy sources.json
Write-Host "[3/3] Copying sources.json..." -ForegroundColor Cyan
Copy-Item -Force (Join-Path $Root "sources.json") (Join-Path $DistDir "sources.json")

Write-Host "`n=== PC BUILD SUCCEEDED ===" -ForegroundColor Green
Get-ChildItem $DistDir | Select-Object Name, @{N='MB';E={[math]::Round($_.Length/1MB,1)}} | Format-Table -AutoSize
Write-Host "Запуск панели: $DistDir\natelefon-pc.exe" -ForegroundColor Cyan
