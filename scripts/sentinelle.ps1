# Sentinelle de JARVIS : relance l'application si elle disparait, sans jamais se battre avec une mise a jour.
# Lancee par la tache planifiee "JARVIS sentinelle" (voir installer-sentinelle.cmd).
$ErrorActionPreference = 'SilentlyContinue'
$mods = Split-Path -Parent $PSScriptRoot
$exe  = Join-Path $mods 'target\release\proxtrace-jarvis.exe'
$log  = Join-Path $mods 'notes\sentinelle.log'
$lock = Join-Path $mods 'notes\maj-en-cours.lock'
function Note($m) { "$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')  $m" | Add-Content -Path $log }
Note "sentinelle demarree (pid $PID)"
$redemarrages = @()
while ($true) {
    Start-Sleep -Seconds 20
    if (Test-Path $lock) { continue }
    $vivant = Get-Process -Name 'proxtrace-jarvis' -ErrorAction SilentlyContinue
    if ($vivant) { continue }
    # plus de trois relances en une heure : on s'arrete plutot que de boucler
    $maintenant = Get-Date
    $redemarrages = $redemarrages | Where-Object { ($maintenant - $_).TotalMinutes -lt 60 }
    if ($redemarrages.Count -ge 3) {
        Note "trop de relances en une heure, sentinelle en pause"
        Start-Sleep -Seconds 600
        continue
    }
    if (Test-Path $exe) {
        Start-Process -FilePath $exe -WorkingDirectory $mods
        $redemarrages += $maintenant
        Note "application relancee"
    } else {
        Note "binaire absent, rien a relancer"
    }
}
