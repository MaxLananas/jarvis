# Nettoyage A / B / C / G — approuvé le 25 décembre
# À lancer par :  powershell -NoProfile -ExecutionPolicy Bypass -File <ce fichier>
# Mesure, supprime, remesure. Aucun fichier personnel n'est touché : ni DCIM, ni Minuit,
# ni Scrappinggoodsite-main, ni 08-Logiciels-Installateurs, ni target\release.

$ErrorActionPreference = 'SilentlyContinue'
$avant = (Get-PSDrive C).Free
"libre au depart : " + [math]::Round($avant / 1GB, 1) + " Go"

# ── A. Cache « File System » de Chrome (8,5 Go) ────────────────────────────────────────────────
# Stockage de fichiers des sites dans les profils 6 et 7. Ce n'est pas un réglage, c'est du cache :
# il se recrée tout seul. Si Chrome tourne, une partie sera verrouillée et simplement ignorée.
Get-ChildItem 'C:\Users\MAXENCE\AppData\Local\Google\Chrome\User Data' -Directory -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -like 'Profile*' -or $_.Name -eq 'Default' } |
    ForEach-Object {
        $fs = Join-Path $_.FullName 'File System'
        if (Test-Path -LiteralPath $fs) {
            $avant_fs = (Get-ChildItem -LiteralPath $fs -Recurse -Force -File -ErrorAction SilentlyContinue |
                         Measure-Object -Sum Length).Sum
            Remove-Item -LiteralPath $fs -Recurse -Force -ErrorAction SilentlyContinue
            $reste = if (Test-Path -LiteralPath $fs) {
                (Get-ChildItem -LiteralPath $fs -Recurse -Force -File -ErrorAction SilentlyContinue |
                 Measure-Object -Sum Length).Sum
            } else { 0 }
            "A  " + $_.Name + " : " + [int](($avant_fs - $reste) / 1MB) + " Mo liberes (reste " + [int]($reste / 1MB) + " Mo)"
        }
    }

# ── B. Vidages mémoire de l'extension Oracle (5,3 Go) ─────────────────────────────────────────
# Des heapdump.hprof laissés par des plantages de la JVM. Ce ne sont pas des sauvegardes : c'est de
# l'état mémoire figé, illisible pour autre chose qu'un débogueur. Aucune valeur.
Get-ChildItem 'C:\Users\MAXENCE\AppData\Roaming\Code\User\workspaceStorage' -Recurse -File -Filter '*.hprof' -ErrorAction SilentlyContinue |
    ForEach-Object {
        $mo = [int]($_.Length / 1MB)
        Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue
        "B  supprime " + $mo + " Mo  " + $_.Name
    }

# ── C. Émulateur Android (5 Go) ───────────────────────────────────────────────────────────────
# L'AVD « Medium_Phone » : image disque, snapshot mémoire, carte SD virtuelle. Recréable depuis
# Android Studio (Device Manager → Create device) en quelques minutes.
if (Test-Path -LiteralPath 'C:\Users\MAXENCE\.android\avd') {
    $t = (Get-ChildItem -LiteralPath 'C:\Users\MAXENCE\.android\avd' -Recurse -Force -File -ErrorAction SilentlyContinue |
          Measure-Object -Sum Length).Sum
    Remove-Item -LiteralPath 'C:\Users\MAXENCE\.android\avd' -Recurse -Force -ErrorAction SilentlyContinue
    "C  emulateur Android : " + [int]($t / 1MB) + " Mo liberes"
}

# ── G. Caches Java : Gradle et Maven (1,2 Go) ─────────────────────────────────────────────────
# Dépendances téléchargées et caches de compilation. Le prochain build Java les retéléchargera.
foreach ($p in @('C:\Users\MAXENCE\.gradle\caches', 'C:\Users\MAXENCE\.m2\repository')) {
    if (Test-Path -LiteralPath $p) {
        $t = (Get-ChildItem -LiteralPath $p -Recurse -Force -File -ErrorAction SilentlyContinue |
              Measure-Object -Sum Length).Sum
        Remove-Item -LiteralPath $p -Recurse -Force -ErrorAction SilentlyContinue
        "G  " + $p + " : " + [int]($t / 1MB) + " Mo liberes"
    }
}

$apres = (Get-PSDrive C).Free
"RESULTAT : " + [math]::Round($avant / 1GB, 1) + " Go libres -> " + [math]::Round($apres / 1GB, 1) + " Go libres  (gagne " + [math]::Round(($apres - $avant) / 1GB, 1) + " Go)"
