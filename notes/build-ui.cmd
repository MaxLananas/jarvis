@echo off
cd /d C:\Users\MAXENCE\Documents\Proxtrace\Mods\desktop
del build-ui.log 2>nul
call npm run build > build-ui.log 2>&1
echo CODE=%ERRORLEVEL% >> build-ui.log
