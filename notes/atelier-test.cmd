@echo off
call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1
cd /d C:\Users\MAXENCE\Documents\Proxtrace\Mods
del notes\atelier-test.log 2>nul
cargo test -p proxtrace-jarvis > notes\atelier-test.log 2>&1
echo CODE=%ERRORLEVEL% >> notes\atelier-test.log
