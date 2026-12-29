@echo off
setlocal
set MODS=%~dp0..
echo ============================================
echo  Installation du gardien de JARVIS
echo  - relance l application si elle disparait
echo  - publie son tunnel pour la reconnexion autonome
echo ============================================
echo.
schtasks /create /f /tn "JARVIS gardien" /sc onlogon /rl limited /tr "powershell -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File \"%MODS%\scripts\gardien.ps1\""
if errorlevel 1 (
  echo ECHEC de la creation de la tache planifiee.
) else (
  echo Tache "JARVIS gardien" creee : elle demarrera a chaque ouverture de session.
)
echo.
echo Demarrage immediat du gardien...
schtasks /run /tn "JARVIS gardien"
ping -n 4 127.0.0.1 >nul
echo.
echo Etat de la tache :
schtasks /query /tn "JARVIS gardien" /fo LIST | findstr /i "Statut Status"
echo.
echo Journal : %MODS%\notes\gardien.log
echo Pour retirer le gardien : schtasks /delete /tn "JARVIS gardien" /f
