@echo off
call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1
cd /d C:\Users\MAXENCE\Documents\My Jarvis\Mods
del notes\tout.log 2>nul
echo === TESTS JARVIS === >> notes\tout.log
cargo test -p my-jarvis >> notes\tout.log 2>&1
echo CODE-TEST=%ERRORLEVEL% >> notes\tout.log
echo === DOCS === >> notes\tout.log
cargo test -p my-jarvis-cli --test docs >> notes\tout.log 2>&1
echo CODE-DOCS=%ERRORLEVEL% >> notes\tout.log
echo === RELEASE === >> notes\tout.log
cargo build --release -p my-jarvis --target-dir target-solide >> notes\tout.log 2>&1
echo CODE-REL=%ERRORLEVEL% >> notes\tout.log
