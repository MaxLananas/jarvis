# My Jarvis One-Line Windows Installer
# Usage: irm https://raw.githubusercontent.com/MaxLananas/jarvis/main/scripts/install.ps1 | iex
$ErrorActionPreference = 'Stop'
$Repo = 'MaxLananas/jarvis'
$InstallDir = Join-Path $env:LOCALAPPDATA 'MyJarvis'
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Write-Host "Installing My Jarvis to $InstallDir..." -ForegroundColor Cyan
$Release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest"
$Asset = $Release.assets | Where-Object { $_.name -like '*windows-msvc.zip' } | Select-Object -First 1
if (-not $Asset) { throw 'No Windows release asset found.' }
$ZipPath = Join-Path $env:TEMP $Asset.name
Invoke-WebRequest -Uri $Asset.browser_download_url -OutFile $ZipPath
Expand-Archive -Path $ZipPath -DestinationPath $InstallDir -Force
Write-Host "My Jarvis installed! Run: $InstallDir\my-jarvis-cli.exe" -ForegroundColor Green
