@echo off
call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1
cd /d C:\Users\MAXENCE\Documents\Proxtrace\Mods
del notes\rel-atelier.log 2>nul
cargo build --release -p proxtrace-jarvis --target-dir target-atelier > notes\rel-atelier.log 2>&1
echo CODE=%ERRORLEVEL% >> notes\rel-atelier.log
dir /b target-atelier\release\proxtrace-jarvis.exe >> notes\rel-atelier.log 2>&1
