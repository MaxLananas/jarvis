# Gardien de JARVIS — version 6 (28 decembre).
#
# Ce que les versions precedentes ont casse, et qui est corrige ici :
#
#   v2 a boucle : elle jugeait le tunnel sur l'age de notes\tunnel.txt. L'application ecrit ce
#   fichier une fois au demarrage puis se tait ; au bout de douze minutes le fichier paraissait
#   perime, le gardien tuait l'application, cloudflared mourait avec elle, une nouvelle adresse
#   naissait, et il fallait tout re-apparier. Quatre adresses mortes en quatorze minutes le
#   28 decembre, la meme soiree.
#
#   Decision v6 : on ne juge plus sur un fichier, on juge sur une **reponse**. Une adresse qui ne
#   repond pas n'est jamais annoncee ; une adresse qui repond n'est jamais tuee.
#
#   Et le defaut change de camp : sans fichier de reglages, on SURVEILLE, on ne relance pas.
#   Un gardien qui ne fait rien est genant ; un gardien qui tue toutes les onze minutes est
#   inutilisable, et c'est ce qu'on avait.
#
# Trois roles :
#   1. annoncer une adresse seulement apres un vrai GET /px1/hello qui repond ;
#   2. ne rien relancer si les interrupteurs sont fermes (defaut : fermes) ;
#   3. journaliser clairement ce qui a ete vu, pour qu'on puisse comprendre sans deviner.

$ErrorActionPreference = 'SilentlyContinue'
$mods    = Split-Path -Parent $PSScriptRoot
$exe     = Join-Path $mods 'target\release\proxtrace-jarvis.exe'
$log     = Join-Path $mods 'notes\gardien.log'
$lock    = Join-Path $mods 'notes\maj-en-cours.lock'
$tunnel  = Join-Path $mods 'notes\tunnel.txt'
$canal   = 'https://ntfy.sh/jarvis-maxence-6x2vq9tp'
$reglages = Join-Path $env:APPDATA 'proxtrace\jarvis\gardien.json'
$curl    = 'C:\Windows\System32\curl.exe'

function Note([string]$m) {
    "$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')  $m" | Add-Content -Path $log
    $lignes = Get-Content -Path $log -ErrorAction SilentlyContinue
    if ($lignes -and $lignes.Count -gt 900) { $lignes | Select-Object -Last 500 | Set-Content -Path $log }
}

function Publier([string]$contenu) {
    if (Test-Path -LiteralPath $curl) { & $curl -s -m 8 -d $contenu $canal | Out-Null }
    else { Invoke-RestMethod -Method Post -Uri $canal -Body $contenu -TimeoutSec 8 | Out-Null }
}

# L'adresse repond-elle vraiment ? C'est la seule preuve qui compte.
function Repond([string]$url) {
    if (-not $url) { return $false }
    for ($essai = 1; $essai -le 2; $essai++) {
        try {
            if (Test-Path -LiteralPath $curl) {
                $code = & $curl -s -o NUL -w '%{http_code}' -m 8 "$url/px1/hello"
                if ($code -and ([int]$code -ge 200) -and ([int]$code -lt 500)) { return $true }
            } else {
                $r = Invoke-WebRequest -Uri "$url/px1/hello" -TimeoutSec 8 -UseBasicParsing
                if ($r.StatusCode -ge 200 -and $r.StatusCode -lt 500) { return $true }
            }
        } catch { }
        Start-Sleep -Seconds 3
    }
    return $false
}

# Les interrupteurs. Absence de fichier = tout ferme : on surveille, on ne touche a rien.
$relanceOk = $false
$tunnelOk  = $false
if (Test-Path -LiteralPath $reglages) {
    try {
        $mode = Get-Content -LiteralPath $reglages -Raw | ConvertFrom-Json
        if ($null -ne $mode.relaunch) { $relanceOk = [bool]$mode.relaunch }
        if ($null -ne $mode.tunnel)   { $tunnelOk  = [bool]$mode.tunnel }
    } catch { Note 'reglages illisibles : je reste prudent (rien n est relance)' }
} else {
    Note 'aucun reglage : mode prudent (surveillance seule)'
}

$autres = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object {
    $_.Name -eq 'powershell.exe' -and $_.ProcessId -ne $PID -and $_.CommandLine -like '*scripts\gardien.ps1*'
})
if ($autres.Count -gt 0) {
    Note ('autre instance deja active (pid ' + $autres[0].ProcessId + ') : sortie sans rien faire')
    exit
}
Note ('gardien v6 demarre (pid ' + $PID + ') relance=' + $relanceOk + ' tunnel=' + $tunnelOk)
Publier "etat=gardien-v6`nrelance=$relanceOk`ntunnel=$tunnelOk`nsource=gardien"

$empreinte = ''
$heureAnnonce = (Get-Date).AddMinutes(-30)
$relances = @()
$dernierEchec = $null
$dejaSignale = $null

while ($true) {
    Start-Sleep -Seconds 30
    $maintenant = Get-Date

    if (Test-Path -LiteralPath $lock) {
        $ageVerrou = ($maintenant - (Get-Item -LiteralPath $lock).LastWriteTime).TotalMinutes
        if ($ageVerrou -lt 25) { continue }
        Note ('verrou de mise a jour perime (' + [int]$ageVerrou + ' min) : ignore et supprime')
        Remove-Item -LiteralPath $lock -Force -ErrorAction SilentlyContinue
    }

    $relances = $relances | Where-Object { ($maintenant - $_).TotalMinutes -lt 60 }
    $vivant = Get-Process -Name 'proxtrace-jarvis' -ErrorAction SilentlyContinue

    # ---- 1. application absente -------------------------------------------------
    if (-not $vivant) {
        if (-not $relanceOk) {
            if (-not $dejaSignale -or ($maintenant - $dejaSignale).TotalMinutes -ge 60) {
                Note 'application absente, relance desactivee : je la laisse fermee'
                Publier "etat=ferme-volontaire`nsource=gardien"
                $dejaSignale = $maintenant
            }
            continue
        }
        if ($relances.Count -ge 4) {
            Note 'trop de relances en une heure : pause de dix minutes'
            Publier "etat=gardien-pause`nsource=gardien"
            Start-Sleep -Seconds 600
            continue
        }
        if (Test-Path -LiteralPath $exe) {
            Note 'relance (processus absent)'
            Start-Process -FilePath $exe -WorkingDirectory $mods
            $relances += $maintenant
            Publier "etat=relance`nsource=gardien"
            Start-Sleep -Seconds 40
        }
        continue
    }

    # ---- 2. application vivante : que dit le fichier tunnel ? --------------------
    $url = ''; $code = ''
    if (Test-Path -LiteralPath $tunnel) {
        $texte = Get-Content -LiteralPath $tunnel -Raw
        $url  = ((($texte -split "`n") | Where-Object { $_ -like 'url=*' }  | Select-Object -First 1) -replace '^url=',  '').Trim()
        $code = ((($texte -split "`n") | Where-Object { $_ -like 'code=*' } | Select-Object -First 1) -replace '^code=', '').Trim()
    }

    if (-not $url) {
        if (-not $dejaSignale -or ($maintenant - $dejaSignale).TotalMinutes -ge 30) {
            Note 'application vivante mais aucune adresse ecrite : rien a annoncer'
            $dejaSignale = $maintenant
        }
        continue
    }

    # ---- 3. l'adresse repond-elle ? --------------------------------------------
    if (Repond $url) {
        $dejaSignale = $null
        $dernierEchec = $null
        $courante = "$url|$code"
        $ageAnnonce = ($maintenant - $heureAnnonce).TotalMinutes
        if ($courante -ne $empreinte -or $ageAnnonce -ge 15) {
            Publier "url=$url`ncode=$code`nverifie=oui`nsource=gardien"
            if ($courante -ne $empreinte) { Note "annonce verifiee : $url" }
            $empreinte = $courante
            $heureAnnonce = $maintenant
        }
        continue
    }

    # ---- 4. l'adresse ne repond pas --------------------------------------------
    # Une adresse morte n'est JAMAIS annoncee. Un tunnel rapide ne se ressuscite pas : il faut une
    # nouvelle session cloudflared, donc un redemarrage de l'application. C'est couteux (nouveau
    # code, nouvel appariement), donc c'est un choix, pas un reflexe.
    if (-not $dernierEchec) { $dernierEchec = $maintenant }
    $minutesMortes = ($maintenant - $dernierEchec).TotalMinutes
    if ($empreinte -ne '') {
        Note "l adresse annoncee ne repond plus : $url"
        Publier "etat=tunnel-mort`nsource=gardien"
        $empreinte = ''
    }
    if ($minutesMortes -ge 15) {
        if ($tunnelOk -and $relances.Count -lt 4) {
            Note ('tunnel mort depuis ' + [int]$minutesMortes + ' min : relance de l application (interrupteur ouvert)')
            Start-Process -FilePath $exe -WorkingDirectory $mods
            $relances += $maintenant
            $dernierEchec = $maintenant
            Publier "etat=relance-tunnel`nsource=gardien"
        } elseif (-not $dejaSignale -or ($maintenant - $dejaSignale).TotalMinutes -ge 20) {
            Note ('tunnel mort depuis ' + [int]$minutesMortes + ' min, relance desactivee : a relancer a la main')
            Publier "etat=tunnel-mort-sans-relance`nsource=gardien"
            $dejaSignale = $maintenant
        }
    }
}
