# Compile l'exe release et le copie la ou on le lance.
# Usage : powershell -File scripts\build-release.ps1 [-Out "chemin\proxtrace.exe"]
param([string]$Out = ".\proxtrace.exe")
$ErrorActionPreference = 'Stop'
$sw = [System.Diagnostics.Stopwatch]::StartNew()
cargo build --release -p proxtrace-app
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Copy-Item -Force "target\release\proxtrace.exe" $Out
$sw.Stop()
Write-Host ("build release : {0:N1}s -> {1}" -f $sw.Elapsed.TotalSeconds, $Out)
