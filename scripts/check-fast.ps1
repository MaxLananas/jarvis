# Chronometre `cargo check` sur tout le workspace.
# Un premier passage froid peut prendre quelques minutes (telechargement + compilation complete);
# les passages suivants, target chaud, doivent tenir sous les 10 secondes sur une machine 16 Go.
# cargo check ne lie pas les binaires : c'est la boucle de verification rapide pendant le dev.
# -j 4 borne le parallelisme : a froid, des dizaines de rustc en parallele qui mappent libcore
# ont epuise le fichier de pagination (erreur 1455) sur la machine du projet. A chaud, seuls
# quelques crates se recompilent, la borne ne coute rien.
$ErrorActionPreference = 'Stop'
$sw = [System.Diagnostics.Stopwatch]::StartNew()
cargo check --workspace -j 4
$code = $LASTEXITCODE
$sw.Stop()
Write-Host ("cargo check : {0:N1}s (code {1})" -f $sw.Elapsed.TotalSeconds, $code)
if ($sw.Elapsed.TotalSeconds -lt 10) { Write-Host "Objectif <10s : atteint (target chaud)." }
exit $code
