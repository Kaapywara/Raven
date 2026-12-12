# Local developer helper script for updating a locally compiled portable raven.exe
# from a WSL workspace. Not intended for updating NSIS/MSI installations.
param(
  [string]$Source = "\\wsl$\Ubuntu\home\matheus\Raven",
  [string]$Target = "$env:USERPROFILE\Raven",
  [switch]$CleanInstall
)

$ErrorActionPreference = "Stop"

$running = Get-Process -Name "raven" -ErrorAction SilentlyContinue
if ($running) {
  throw "O aplicativo Raven está aberto (PID: $($running.Id -join ', ')). Feche o Raven antes de atualizar o raven.exe."
}

Write-Host "Sincronizando código do Raven ($Source -> $Target)..." -ForegroundColor Cyan
robocopy $Source $Target /E /XD .git node_modules dist target | Out-Null
if ($LASTEXITCODE -ge 8) {
  throw "robocopy falhou com código $LASTEXITCODE"
}

Set-Location $Target

$lockHashFile = Join-Path $Target ".npm-lock.sha256"
$currentLockHash = (Get-FileHash (Join-Path $Target "package-lock.json") -Algorithm SHA256).Hash
$previousLockHash = if (Test-Path $lockHashFile) { (Get-Content $lockHashFile -Raw).Trim() } else { "" }

if ($CleanInstall -or -not (Test-Path "$Target\node_modules") -or ($currentLockHash -ne $previousLockHash)) {
  Write-Host "Instalando dependências npm (package-lock.json atualizado)..." -ForegroundColor Cyan
  npm ci
  if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
  $currentLockHash | Out-File -Encoding utf8NoBOM $lockHashFile
}

Write-Host "Compilando raven.exe nativo (release)..." -ForegroundColor Cyan
npx tauri build --no-bundle
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$builtExe = Join-Path $Target "src-tauri\target\release\raven.exe"
$rootExe = Join-Path $Target "raven.exe"

Write-Host "Atualizando $rootExe..." -ForegroundColor Cyan
Copy-Item $builtExe $rootExe -Force

Write-Host "Raven atualizado com sucesso! Abra pelo atalho na Área de Trabalho." -ForegroundColor Green
