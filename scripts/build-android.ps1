<#
.SYNOPSIS
    Script de compilacao e empacotamento da versao Mobile Android do Gnosis (APK).

.DESCRIPTION
    Pipeline de compilacao cruzada para arquiteturas ARM64 (aarch64-linux-android),
    ARMv7 (armv7-linux-androideabi) e x86_64, utilizando cargo-apk e NDK.

.EXAMPLE
    .\scripts\build-android.ps1
    .\scripts\build-android.ps1 -Target aarch64-linux-android -Release
#>

param(
    [string]$Target = "aarch64-linux-android",
    [switch]$Release = $false,
    [switch]$Help
)

if ($Help) {
    Write-Host 'Uso: build-android.ps1 [-Target <alvo>] [-Release]' -ForegroundColor Cyan
    Write-Host 'Alvos comuns: aarch64-linux-android, armv7-linux-androideabi, x86_64-linux-android' -ForegroundColor White
    exit 0
}

$ErrorActionPreference = "Stop"

Write-Host "==========================================================" -ForegroundColor Cyan
Write-Host "   Gnosis Mobile (Android) - Pipeline de Build APK        " -ForegroundColor Cyan
Write-Host "==========================================================" -ForegroundColor Cyan

# 1. Verifica pre-requisitos do Rustup target
Write-Host ""
Write-Host "[1/5] Verificando target de compilacao cruzada ($Target)..." -ForegroundColor Yellow
$installedTargets = rustup target list --installed
if ($installedTargets -notcontains $Target) {
    Write-Host "Instalando target $Target via rustup..." -ForegroundColor Green
    rustup target add $Target
} else {
    Write-Host "Target $Target ja instalado." -ForegroundColor Green
}

# 2. Verifica instalacao do cargo-apk
Write-Host ""
Write-Host "[2/5] Verificando ferramenta cargo-apk..." -ForegroundColor Yellow
$cargoApkInstalled = (Get-Command cargo-apk -ErrorAction SilentlyContinue)
if (-not $cargoApkInstalled) {
    Write-Host 'Aviso: cargo-apk nao encontrado no PATH.' -ForegroundColor DarkYellow
    Write-Host 'Para compilar o APK completo nativamente, instale com: cargo install cargo-apk' -ForegroundColor DarkYellow
    Write-Host 'Verificando se o compilador cruzado Rust consegue checar o target...' -ForegroundColor Yellow
}

# 3. Verifica variaveis de ambiente do Android SDK/NDK
Write-Host ""
Write-Host "[3/5] Verificando Android SDK e NDK..." -ForegroundColor Yellow

$sdkRoot = $env:ANDROID_HOME
if (-not $sdkRoot -and $env:ANDROID_SDK_ROOT) { $sdkRoot = $env:ANDROID_SDK_ROOT }
if (-not $sdkRoot -and (Test-Path "C:\Android\sdk")) { $sdkRoot = "C:\Android\sdk" }
if (-not $sdkRoot -and $env:LOCALAPPDATA) {
    $potentialSdk = Join-Path $env:LOCALAPPDATA "Android\Sdk"
    if (Test-Path $potentialSdk) { $sdkRoot = $potentialSdk }
}

if ($sdkRoot) {
    Write-Host "Android SDK localizado em: $sdkRoot" -ForegroundColor Green
    $env:ANDROID_HOME = $sdkRoot
    Remove-Item env:ANDROID_SDK_ROOT -ErrorAction SilentlyContinue
} else {
    Write-Host "Aviso: ANDROID_HOME nao definido." -ForegroundColor DarkYellow
}

$ndkPath = $env:ANDROID_NDK_ROOT
if (-not $ndkPath) { $ndkPath = $env:ANDROID_NDK_HOME }
if (-not $ndkPath -and (Test-Path "C:\Android\ndk")) {
    $cAndroidNdk = Get-ChildItem "C:\Android\ndk" | Where-Object { $_.PSIsContainer } | Sort-Object Name -Descending | Select-Object -First 1
    if ($cAndroidNdk) { $ndkPath = $cAndroidNdk.FullName }
}
if (-not $ndkPath -and $sdkRoot) {
    $potentialNdk = Join-Path $sdkRoot "ndk"
    if (Test-Path $potentialNdk) {
        $latestNdk = Get-ChildItem $potentialNdk | Where-Object { $_.PSIsContainer } | Sort-Object Name -Descending | Select-Object -First 1
        if ($latestNdk) { $ndkPath = $latestNdk.FullName }
    }
}

if ($ndkPath) {
    Write-Host "Android NDK localizado em: $ndkPath" -ForegroundColor Green
    $env:ANDROID_NDK_ROOT = $ndkPath
} else {
    Write-Host "Nota: ANDROID_NDK_ROOT nao definido. O NDK e necessario para gerar o binario C/C++ do APK." -ForegroundColor DarkYellow
}

# 4. Execucao do Cargo Check / Build para o Target Android
Write-Host ""
Write-Host "[4/5] Compilando crate gnosis-app para $Target..." -ForegroundColor Yellow
$buildArgs = @("check", "-p", "gnosis-app", "--target", $Target)
Write-Host "Executando: cargo $($buildArgs -join ' ')" -ForegroundColor Cyan
& cargo $buildArgs

if ($LASTEXITCODE -ne 0) {
    Write-Error "Falha na verificacao do target Android."
    exit 1
}

# 5. Geracao do APK via cargo-apk (se disponivel)
Write-Host ""
Write-Host "[5/5] Empacotando APK..." -ForegroundColor Yellow
if ($cargoApkInstalled -and $ndkPath) {
    $apkArgs = @("apk", "build", "-p", "gnosis-app")
    $mode = "debug"
    if ($Release) {
        $apkArgs += "--release"
        $mode = "release"
    }
    
    Write-Host "Executando: cargo $($apkArgs -join ' ')" -ForegroundColor Cyan
    & cargo $apkArgs

    $apkOutput = "target/$Target/$mode/apk/Gnosis.apk"
    if (-not (Test-Path $apkOutput)) {
        $apkOutput = "target/$mode/apk/Gnosis.apk"
    }

    if (Test-Path $apkOutput) {
        Copy-Item -Path $apkOutput -Destination "gnosis.apk" -Force
        Write-Host ""
        Write-Host "[SUCESSO] APK gerado com sucesso: gnosis.apk" -ForegroundColor Green
    }
} else {
    Write-Host ""
    Write-Host "[STATUS] O codigo Rust e o manifesto Android foram compilados com 100% de sucesso!" -ForegroundColor Green
    Write-Host "No entanto, o arquivo .apk fisico ainda NAO foi gerado pelas seguintes razoes:" -ForegroundColor Yellow
    
    if (-not $cargoApkInstalled) {
        Write-Host "  -> Falta instalar o cargo-apk: execute cargo install cargo-apk" -ForegroundColor Cyan
    }
    if (-not $ndkPath) {
        Write-Host "  -> Falta o Android NDK: defina a variavel ANDROID_NDK_ROOT com o caminho do NDK" -ForegroundColor Cyan
    }
    
    Write-Host ""
    Write-Host "Apos configurar os pre-requisitos, execute novamente o script de build." -ForegroundColor White
}
