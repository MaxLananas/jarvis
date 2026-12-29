$racine='C:\Users\MAXENCE\Documents\Proxtrace\Mods'
$neuf = Join-Path $racine 'target-solide\release\proxtrace-jarvis.exe'
$vise = Join-Path $racine 'target\release\proxtrace-jarvis.exe'
$vieux= Join-Path $racine 'target\release\proxtrace-jarvis.avant-atelier.bin'
$journal = Join-Path $racine 'notes\bascule4.log'
function J($m){ "$(Get-Date -Format 'HH:mm:ss')  $m" | Add-Content -Path $journal }
'' | Set-Content -Path $journal
J ('neuf : ' + (Get-Item $neuf).Length + ' o')
if (Test-Path $vieux) { Remove-Item $vieux -Force }
Rename-Item -LiteralPath $vise -NewName 'proxtrace-jarvis.avant-atelier.bin' -Force
try {
  Copy-Item -LiteralPath $neuf -Destination $vise -Force
  $a=(Get-FileHash $vise -Algorithm SHA256).Hash; $b=(Get-FileHash $neuf -Algorithm SHA256).Hash
  J ('copie : ' + (Get-Item $vise).Length + ' o, identique : ' + ($a -eq $b))
  if ($a -ne $b) { throw 'empreinte differente' }
} catch {
  J ('ECHEC copie : ' + $_.Exception.Message + ' -> restauration de l ancien')
  Copy-Item -LiteralPath $vieux -Destination $vise -Force
}
$avant = @(Get-Process -Name 'proxtrace-jarvis' -ErrorAction SilentlyContinue)
foreach ($p in $avant) { J ('fermeture pid ' + $p.Id); Stop-Process -Id $p.Id -Force }
Start-Sleep -Seconds 4
if (Test-Path -LiteralPath (Join-Path $racine 'notes\tunnel.txt')) {
  Rename-Item -LiteralPath (Join-Path $racine 'notes\tunnel.txt') -NewName 'tunnel.avant-atelier.txt' -Force
}
Start-Process -FilePath $vise -WorkingDirectory $racine
Start-Sleep -Seconds 40
$apres = @(Get-Process -Name 'proxtrace-jarvis' -ErrorAction SilentlyContinue)
foreach ($p in $apres) { J ('relance pid ' + $p.Id + ' demarre ' + $p.StartTime.ToString('HH:mm:ss')) }
$t = Join-Path $racine 'notes\tunnel.txt'
if (Test-Path -LiteralPath $t) {
  J ('tunnel : ' + ((Get-Content -LiteralPath $t -Raw) -replace "`n", ' | '))
} else { J 'tunnel : pas encore de fichier' }
