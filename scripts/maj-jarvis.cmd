@echo off
setlocal
rem Mise a jour de JARVIS. Ordre corrige le 26 decembre : on ferme l application AVANT de
rem sauvegarder le binaire (un exe en cours d execution est verrouille et copy echoue :
rem "fichier utilise par un autre processus"), et on verifie que la fermeture a bien eu lieu
rem avant de toucher a quoi que ce soit.
set MODS=%~dp0..
cd /d "%MODS%"
set LOG=%MODS%\notes\maj-jarvis.log
set EXE=%MODS%\target\release\proxtrace-jarvis.exe
set OLD=%EXE%.avant.exe
set LOCK=%MODS%\notes\maj-en-cours.lock
set CURL=C:\Windows\System32\curl.exe
set CANAL=https://ntfy.sh/jarvis-maxence-6x2vq9tp

echo ==== Mise a jour : %DATE% %TIME% ==== > "%LOG%"
"%CURL%" -s -m 8 -d "maj=debut" %CANAL% >nul 2>&1
echo en cours > "%LOCK%"

rem ---- portillon 1 : l interface (elle est embarquee dans le binaire) ----
echo --- interface --- >> "%LOG%"
"%CURL%" -s -m 8 -d "maj=interface" %CANAL% >nul 2>&1
call npm --prefix "%MODS%\desktop" run build >> "%LOG%" 2>&1
if errorlevel 1 goto echec_interface

rem ---- portillon 2 : fermer l application et le verifier ----
echo --- fermeture --- >> "%LOG%"
taskkill /IM proxtrace-jarvis.exe /F >> "%LOG%" 2>&1
set essais=0
:attente
tasklist /FI "IMAGENAME eq proxtrace-jarvis.exe" | find /i "proxtrace-jarvis.exe" >nul
if errorlevel 1 goto ferme
set /a essais+=1
if %essais% geq 20 goto fermeture_ratee
ping -n 2 127.0.0.1 >nul
goto attente
:fermeture_ratee
echo L APPLICATION NE SE FERME PAS - abandon, rien n a ete touche >> "%LOG%"
"%CURL%" -s -m 8 -d "maj=echec-fermeture" %CANAL% >nul 2>&1
del /q "%LOCK%" 2>nul
exit /b 1
:ferme
echo --- application fermee --- >> "%LOG%"

rem ---- portillon 3 : sauvegarde (possible maintenant que le binaire est libre) ----
copy /y "%EXE%" "%OLD%" >> "%LOG%" 2>&1
if errorlevel 1 goto echec_sauvegarde

call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1
echo --- compilation --- >> "%LOG%"
"%CURL%" -s -m 8 -d "maj=compilation" %CANAL% >nul 2>&1
cargo build --release -p proxtrace-jarvis >> "%LOG%" 2>&1
if errorlevel 1 goto echec_compilation

echo --- tests unitaires --- >> "%LOG%"
"%CURL%" -s -m 8 -d "maj=tests" %CANAL% >nul 2>&1
cargo test --release -p proxtrace-jarvis --lib >> "%LOG%" 2>&1
if errorlevel 1 goto echec_tests

echo --- tests de documentation --- >> "%LOG%"
cargo test --release -p proxtrace-app --test docs >> "%LOG%" 2>&1
if errorlevel 1 goto echec_docs

echo Interface, build et tests verts >> "%LOG%"
"%CURL%" -s -m 8 -d "maj=ok" %CANAL% >nul 2>&1
goto relance

:echec_interface
echo INTERFACE ECHOUEE - application non touchee >> "%LOG%"
"%CURL%" -s -m 8 -d "maj=echec-interface" %CANAL% >nul 2>&1
del /q "%LOCK%" 2>nul
exit /b 1

:echec_sauvegarde
echo SAUVEGARDE ECHOUEE - relance de l application existante >> "%LOG%"
"%CURL%" -s -m 8 -d "maj=echec-sauvegarde" %CANAL% >nul 2>&1
goto relance

:echec_compilation
echo COMPILATION ECHOUEE - retour a la version precedente >> "%LOG%"
"%CURL%" -s -m 8 -d "maj=echec-compilation" %CANAL% >nul 2>&1
copy /y "%OLD%" "%EXE%" >> "%LOG%" 2>&1
goto relance

:echec_tests
echo TESTS ECHOUES - retour a la version precedente >> "%LOG%"
"%CURL%" -s -m 8 -d "maj=echec-tests" %CANAL% >nul 2>&1
copy /y "%OLD%" "%EXE%" >> "%LOG%" 2>&1
goto relance

:echec_docs
echo TESTS DE DOCUMENTATION ECHOUES - retour a la version precedente >> "%LOG%"
"%CURL%" -s -m 8 -d "maj=echec-docs" %CANAL% >nul 2>&1
copy /y "%OLD%" "%EXE%" >> "%LOG%" 2>&1
goto relance

:relance
del /q "%LOCK%" 2>nul
echo --- relance --- >> "%LOG%"
taskkill /IM proxtrace-jarvis.exe /F >> "%LOG%" 2>&1
ping -n 3 127.0.0.1 >nul
start "" "%EXE%"
ping -n 12 127.0.0.1 >nul
tasklist /FI "IMAGENAME eq proxtrace-jarvis.exe" | find /i "proxtrace-jarvis.exe" >nul
if errorlevel 1 (echo LA RELANCE A ECHOUE - le gardien reprend la main >> "%LOG%"
"%CURL%" -s -m 8 -d "maj=relance-morte" %CANAL% >nul 2>&1
exit /b 2)
tasklist /FI "IMAGENAME eq proxtrace-jarvis.exe" >> "%LOG%" 2>&1
"%CURL%" -s -m 8 -d "maj=relance" %CANAL% >nul 2>&1
echo Termine. >> "%LOG%"
endlocal
exit /b 0
