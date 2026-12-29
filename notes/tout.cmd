@echo off
call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1
cd /d C:\Users\MAXENCE\Documents\Proxtrace\Mods
del notes\tout.log 2>nul
echo === TESTS JARVIS === >> notes\tout.log
cargo test -p proxtrace-jarvis >> notes\tout.log 2>&1
echo CODE-TEST=%ERRORLEVEL% >> notes\tout.log
echo === DOCS === >> notes\tout.log
cargo test -p proxtrace-app --test docs >> notes\tout.log 2>&1
echo CODE-DOCS=%ERRORLEVEL% >> notes\tout.log
echo === RELEASE === >> notes\tout.log
cargo build --release -p proxtrace-jarvis --target-dir target-solide >> notes\tout.log 2>&1
echo CODE-REL=%ERRORLEVEL% >> notes\tout.log
