# Compile l'exe release et le copie la ou on le lance.
# Usage : powershell -File scripts\build-release.ps1 [-Out "chemin\my-jarvis-cli.exe"]
param([string]$Out = ".\my-jarvis-cli.exe")
$ErrorActionPreference = 'Stop'
$sw = [System.Diagnostics.Stopwatch]::StartNew()
cargo build --release -p my-jarvis-cli
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Copy-Item -Force "target\release\my-jarvis-cli.exe" $Out
$sw.Stop()
Write-Host ("build release : {0:N1}s -> {1}" -f $sw.Elapsed.TotalSeconds, $Out)
