@echo off
call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1
cd /d C:\Users\MAXENCE\Documents\My Jarvis\Mods
del notes\lexique.log 2>nul
cargo test -p my-jarvis lexicon > notes\lexique.log 2>&1
echo CODE=%ERRORLEVEL% >> notes\lexique.log
