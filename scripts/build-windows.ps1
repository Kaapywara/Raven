# Build Raven 0.3.0 on Windows x64 and optionally place a shortcut with the ink Raven icon on Desktop.
# Usage (PowerShell on Windows):
#   .\scripts\build-windows.ps1
#   .\scripts\build-windows.ps1 -CreateDesktopShortcut

param(
    [switch]$CreateDesktopShortcut
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
Set-Location $RepoRoot

Write-Host "=== Raven 0.3.0 — Build Windows x64 ===" -ForegroundColor Cyan

foreach ($tool in @("node", "npm", "cargo", "rustc")) {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        throw "Ferramenta obrigatória ausente no Windows: '$tool'. Instale Node.js 20+ e Rust (rustup.rs) + C++ Build Tools."
    }
}

npm install
npm run typecheck
npm run lint
npm test
npm run tauri build

$ExePath = Join-Path $RepoRoot "src-tauri\target\release\raven.exe"
$IconPath = Join-Path $RepoRoot "src-tauri\icons\icon.ico"
$NsisDir = Join-Path $RepoRoot "src-tauri\target\release\bundle\nsis"

Write-Host "`nBuild concluído!" -ForegroundColor Green
Write-Host "Executável: $ExePath"
Write-Host "Instalador NSIS (cria atalho na Área de Trabalho automaticamente): $NsisDir"

if ($CreateDesktopShortcut -and (Test-Path $ExePath)) {
    # Respects OneDrive-redirected Desktop folders automatically
    $DesktopDir = [Environment]::GetFolderPath("Desktop")
    $ShortcutPath = Join-Path $DesktopDir "Raven.lnk"
    $Shell = New-Object -ComObject WScript.Shell
    $Shortcut = $Shell.CreateShortcut($ShortcutPath)
    $Shortcut.TargetPath = $ExePath
    $Shortcut.WorkingDirectory = Split-Path $ExePath -Parent
    $Shortcut.IconLocation = $IconPath
    $Shortcut.Description = "Raven — Baixador local de mídias autorizadas"
    $Shortcut.Save()
    Write-Host "Atalho com ícone criado na Área de Trabalho: $ShortcutPath" -ForegroundColor Green
}
