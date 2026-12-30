@echo off
cd /d C:\Users\MAXENCE\Documents\My Jarvis\Mods\desktop
del build-ui.log 2>nul
call npm run build > build-ui.log 2>&1
echo CODE=%ERRORLEVEL% >> build-ui.log
