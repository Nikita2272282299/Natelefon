<#
.SYNOPSIS
    Сборка Natelefon Android APK (mobile / tv / all) под Windows.
.EXAMPLE
    .\build.ps1                    # mobile debug APKs (arm64-v8a, armeabi-v7a, x86_64, universal)
    .\build.ps1 -Flavor tv         # Android TV (Leanback) debug APKs
    .\build.ps1 -Flavor all        # Оба варианта: mobile + tv
    .\build.ps1 -Flavor all -Release
#>
param(
    [ValidateSet("mobile", "tv", "all")]
    [string]$Flavor = "mobile",
    [switch]$Release,
    [switch]$SkipRust,
    [switch]$SkipNativeDownload,
    [string[]]$Abis = @("arm64-v8a", "armeabi-v7a", "x86_64"),
    [string]$SingBoxVersion = "1.14.11",
    [string]$Tun2ProxyVersion = "0.8.10"
)

$ErrorActionPreference = "Stop"
$Root = $PSScriptRoot
$RustDir = Join-Path $Root "rust_core"
$AndroidDir = Join-Path $Root "android"
$JniLibsDir = Join-Path $AndroidDir "app\src\main\jniLibs"
$ThirdPartyDir = Join-Path $Root "third_party"
$AssetsDir = Join-Path $AndroidDir "app\src\main\assets"

function Ensure-EnvVar($name, $fallback) {
    $val = [System.Environment]::GetEnvironmentVariable($name, "Process")
    if (-not $val) { $val = [System.Environment]::GetEnvironmentVariable($name, "User") }
    if (-not $val -and (Test-Path $fallback)) { $val = $fallback }
    if ($val) { [System.Environment]::SetEnvironmentVariable($name, $val, "Process") }
    return $val
}

$cargoHome = Ensure-EnvVar "CARGO_HOME" "D:\dev\cargo"
$rustupHome = Ensure-EnvVar "RUSTUP_HOME" "D:\dev\rustup"
$javaHome = Ensure-EnvVar "JAVA_HOME" "D:\dev\jdk17"
$androidHome = Ensure-EnvVar "ANDROID_HOME" "D:\dev\android-sdk"
$gradleHome = Ensure-EnvVar "GRADLE_USER_HOME" "D:\dev\.gradle"

if (-not $env:ANDROID_SDK_ROOT -and $androidHome) { $env:ANDROID_SDK_ROOT = $androidHome }

$ndkHome = [System.Environment]::GetEnvironmentVariable("ANDROID_NDK_HOME", "Process")
if (-not $ndkHome) { $ndkHome = [System.Environment]::GetEnvironmentVariable("ANDROID_NDK_HOME", "User") }
if (-not $ndkHome -and $androidHome -and (Test-Path (Join-Path $androidHome "ndk"))) {
    $latestNdk = Get-ChildItem (Join-Path $androidHome "ndk") -Directory | Sort-Object Name -Descending | Select-Object -First 1
    if ($latestNdk) { $ndkHome = $latestNdk.FullName }
}
if ($ndkHome) { $env:ANDROID_NDK_HOME = $ndkHome }

$extraPaths = @(
    "$cargoHome\bin",
    "D:\dev\mingw64\bin",
    "$javaHome\bin",
    "$androidHome\platform-tools",
    "$androidHome\cmdline-tools\latest\bin",
    "D:\dev\gradle\bin"
) | Where-Object { $_ -and (Test-Path $_) }
$env:PATH = (($extraPaths -join ';') + ';' + $env:PATH)

Write-Host "=== Natelefon Build (Flavor=$Flavor) ===" -ForegroundColor Cyan
Write-Host "JAVA_HOME       = $env:JAVA_HOME"
Write-Host "ANDROID_HOME    = $env:ANDROID_HOME"
Write-Host "ANDROID_NDK_HOME= $env:ANDROID_NDK_HOME"
Write-Host "CARGO_HOME      = $env:CARGO_HOME"
Write-Host "ABIs            = $($Abis -join ', ')"

New-Item -ItemType Directory -Force -Path $JniLibsDir, $ThirdPartyDir, $AssetsDir | Out-Null

$rootSources = Join-Path $Root "sources.json"
if (Test-Path $rootSources) {
    Copy-Item -Force $rootSources (Join-Path $AssetsDir "sources.json")
    Write-Host "[1/5] Synced sources.json -> app/src/main/assets/sources.json" -ForegroundColor Green
}

$sdkEscaped = $env:ANDROID_HOME -replace '\\', '/'
Set-Content -Path (Join-Path $AndroidDir "local.properties") -Value "sdk.dir=$sdkEscaped" -Encoding ASCII

function Download-IfMissing($url, $dest) {
    if (-not (Test-Path $dest) -or (Get-Item $dest).Length -lt 10240) {
        Write-Host "  Downloading $url"
        & curl.exe -fL --retry 3 -sS -o $dest $url
        if ($LASTEXITCODE -ne 0) { throw "Не удалось скачать: $url" }
    } else {
        Write-Host "  Cached: $(Split-Path $dest -Leaf)"
    }
}

function Expand-ArchiveAny($archive, $destDir) {
    if (Test-Path $destDir) { Remove-Item -Recurse -Force $destDir }
    New-Item -ItemType Directory -Force -Path $destDir | Out-Null
    $sevenZip = "C:\Program Files\7-Zip\7z.exe"
    if ($archive -match '\.tar\.gz$') {
        & tar.exe -xzf $archive -C $destDir
        if ($LASTEXITCODE -ne 0) { throw "tar failed for $archive" }
    } elseif (Test-Path $sevenZip) {
        & $sevenZip x -y -o"$destDir" $archive | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "7z failed for $archive" }
    } else {
        Expand-Archive -Force -Path $archive -DestinationPath $destDir
    }
}

if (-not $SkipNativeDownload) {
    Write-Host "[2/5] Preparing sing-box v$SingBoxVersion native binaries..." -ForegroundColor Green
    $sbAbiMap = @{ "arm64-v8a" = "arm64"; "armeabi-v7a" = "arm"; "x86_64" = "amd64" }
    foreach ($abi in $Abis) {
        if (-not $sbAbiMap.ContainsKey($abi)) { continue }
        $targetSo = Join-Path $JniLibsDir "$abi\libsingbox.so"
        if (Test-Path $targetSo) { Write-Host "  OK: $abi/libsingbox.so"; continue }
        $arch = $sbAbiMap[$abi]
        $tgz = Join-Path $ThirdPartyDir "sing-box-$SingBoxVersion-android-$arch.tar.gz"
        $url = "https://github.com/SagerNet/sing-box/releases/download/v$SingBoxVersion/sing-box-$SingBoxVersion-android-$arch.tar.gz"
        Download-IfMissing $url $tgz
        $extract = Join-Path $ThirdPartyDir "_extract_sb_$arch"
        Expand-ArchiveAny $tgz $extract
        $bin = Get-ChildItem -Path $extract -Recurse -Filter "sing-box" -File | Select-Object -First 1
        if (-not $bin) { throw "Бинарник sing-box не найден в архиве $tgz" }
        New-Item -ItemType Directory -Force -Path (Join-Path $JniLibsDir $abi) | Out-Null
        Copy-Item -Force $bin.FullName $targetSo
        Remove-Item -Recurse -Force $extract
    }

    Write-Host "[3/5] Preparing tun2proxy v$Tun2ProxyVersion Android libraries..." -ForegroundColor Green
    $needT2p = $false
    foreach ($abi in $Abis) {
        if (-not (Test-Path (Join-Path $JniLibsDir "$abi\libtun2proxy.so"))) { $needT2p = $true }
    }
    if ($needT2p) {
        $t2pZip = Join-Path $ThirdPartyDir "tun2proxy-android-libs-$Tun2ProxyVersion.zip"
        $t2pUrl = "https://github.com/tun2proxy/tun2proxy/releases/download/v$Tun2ProxyVersion/tun2proxy-android-libs.zip"
        Download-IfMissing $t2pUrl $t2pZip
        $extract = Join-Path $ThirdPartyDir "_extract_t2p"
        Expand-ArchiveAny $t2pZip $extract
        foreach ($abi in $Abis) {
            $found = Get-ChildItem -Path $extract -Recurse -Filter "libtun2proxy.so" -File |
                Where-Object { $_.Directory.Name -eq $abi } | Select-Object -First 1
            if ($found) {
                New-Item -ItemType Directory -Force -Path (Join-Path $JniLibsDir $abi) | Out-Null
                Copy-Item -Force $found.FullName (Join-Path $JniLibsDir "$abi\libtun2proxy.so")
            }
        }
        Remove-Item -Recurse -Force $extract
    } else {
        Write-Host "  OK: libtun2proxy.so already installed"
    }
} else {
    Write-Host "[2-3/5] Skipping native engine downloads (-SkipNativeDownload)" -ForegroundColor Yellow
}

if (-not $SkipRust) {
    Write-Host "[4/5] Building Rust core (natelefon_core) via cargo-ndk..." -ForegroundColor Green
    $abiArgs = @()
    foreach ($abi in $Abis) { $abiArgs += "-t"; $abiArgs += $abi }
    Push-Location $RustDir
    try {
        $cmdArgs = @("ndk") + $abiArgs + @("-P", "24", "-o", $JniLibsDir, "build", "--release")
        & cargo @cmdArgs
        if ($LASTEXITCODE -ne 0) { throw "cargo-ndk build failed!" }
    } finally { Pop-Location }
} else {
    Write-Host "[4/5] Skipping Rust build (-SkipRust)" -ForegroundColor Yellow
}

Write-Host "[5/5] Building Android APKs via Gradle..." -ForegroundColor Green
$buildType = if ($Release) { "Release" } else { "Debug" }
$tasks = switch ($Flavor) {
    "mobile" { @("assembleMobile$buildType") }
    "tv"     { @("assembleTv$buildType") }
    "all"    { @("assembleMobile$buildType", "assembleTv$buildType") }
}
$gradleExe = if (Test-Path (Join-Path $AndroidDir "gradlew.bat")) {
    Join-Path $AndroidDir "gradlew.bat"
} elseif (Get-Command gradle -ErrorAction SilentlyContinue) {
    (Get-Command gradle).Source
} else {
    throw "Gradle не найден."
}

Push-Location $AndroidDir
try {
    & $gradleExe @tasks --no-daemon
    if ($LASTEXITCODE -ne 0) { throw "Gradle build failed!" }
} finally { Pop-Location }

$sub = if ($Release) { "release" } else { "debug" }
$flavorDirs = if ($Flavor -eq "all") { @("mobile", "tv") } else { @($Flavor) }
Write-Host "`n=== BUILD SUCCEEDED ===" -ForegroundColor Green
foreach ($fd in $flavorDirs) {
    $apkDir = Join-Path $AndroidDir "app\build\outputs\apk\$fd\$sub"
    Get-ChildItem -Path $apkDir -Filter "*.apk" -ErrorAction SilentlyContinue | ForEach-Object {
        Write-Host "APK [$fd]: $($_.FullName) ($([math]::Round($_.Length/1MB,1)) MB)" -ForegroundColor Cyan
    }
}
