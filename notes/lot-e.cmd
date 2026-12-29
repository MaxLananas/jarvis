@echo off
call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1
cd /d C:\Users\MAXENCE\Documents\Proxtrace\Mods\desktop
del build-ui.log 2>nul
call npm run build > build-ui.log 2>&1
echo CODE=%ERRORLEVEL% >> build-ui.log
cd /d C:\Users\MAXENCE\Documents\Proxtrace\Mods
del notes\test6.log 2>nul
cargo test -p proxtrace-jarvis > notes\test6.log 2>&1
echo CODE=%ERRORLEVEL% >> notes\test6.log
del notes\release3.log 2>nul
cargo build --release -p proxtrace-jarvis --target-dir target-solide > notes\release3.log 2>&1
echo CODE=%ERRORLEVEL% >> notes\release3.log
