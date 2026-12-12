param(
  [string]$Source = "\\wsl$\Ubuntu\home\matheus\Raven",
  [string]$Target = "$env:USERPROFILE\Raven",
  [switch]$CleanInstall
)

$ErrorActionPreference = "Stop"

Write-Host "Sincronizando código do Raven ($Source -> $Target)..." -ForegroundColor Cyan
robocopy $Source $Target /E /XD .git node_modules dist target | Out-Null
if ($LASTEXITCODE -ge 8) {
  throw "robocopy falhou com código $LASTEXITCODE"
}

Set-Location $Target

if ($CleanInstall -or -not (Test-Path "$Target\node_modules")) {
  Write-Host "Instalando dependências npm..." -ForegroundColor Cyan
  npm ci
  if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "Compilando raven.exe nativo (release)..." -ForegroundColor Cyan
npx tauri build --no-bundle
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$builtExe = Join-Path $Target "src-tauri\target\release\raven.exe"
$rootExe = Join-Path $Target "raven.exe"

Write-Host "Atualizando $rootExe..." -ForegroundColor Cyan
Copy-Item $builtExe $rootExe -Force

Write-Host "Raven atualizado com sucesso! Abra pelo atalho na Área de Trabalho." -ForegroundColor Green
