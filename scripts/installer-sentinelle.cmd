@echo off
setlocal
set MODS=%~dp0..
echo Installation de la sentinelle JARVIS (relance automatique de l application).
schtasks /create /f /tn "JARVIS sentinelle" /sc onlogon /rl limited /tr "powershell -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File \"%MODS%\scripts\sentinelle.ps1\""
if errorlevel 1 (echo ECHEC de la creation de la tache) else (echo Tache "JARVIS sentinelle" installee : elle demarrera a chaque ouverture de session.)
echo Pour la lancer tout de suite : schtasks /run /tn "JARVIS sentinelle"
echo Pour la retirer : schtasks /delete /tn "JARVIS sentinelle" /f
