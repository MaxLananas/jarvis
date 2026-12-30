@echo off
echo === GITIGNORE ===
echo.>> .gitignore
echo # Nettoyage push GitHub prive>> .gitignore
echo /notes/tunnel.txt>> .gitignore
echo /notes/cloudflared.log>> .gitignore
echo /notes/*.log>> .gitignore
echo /*.log>> .gitignore
echo /batch_*.bat>> .gitignore
echo /_probe/>> .gitignore
echo /jarvis-overhaul/>> .gitignore
echo /jarvis-overhaul-wt/>> .gitignore
echo /%%SystemDrive%%/>> .gitignore
echo .env>> .gitignore
echo *.db>> .gitignore
echo === UNTRACK ===
git rm -r --cached --ignore-unmatch notes/tunnel.txt
git rm -r --cached --ignore-unmatch "%%SystemDrive%%"
echo === ADD ===
git add -A
echo ADD_EXIT=%ERRORLEVEL%
git diff --cached --name-only | find /c /v ""
echo === SCAN SECRETS STAGED doit etre vide ===
git diff --cached --name-only | findstr /i /c:"tunnel.txt" /c:"SystemDrive" /c:".env" /c:"paired.json"
echo SCAN_DONE
echo === COMMIT ===
git commit -m "Import complet JARVIS v28 - nettoyage, tunnel.txt et caches exclus du depot"
echo COMMIT_EXIT=%ERRORLEVEL%
echo === REPO ===
gh repo create jarvis --private
echo GH_CREATE_EXIT=%ERRORLEVEL%
git remote add origin https://github.com/MaxLananas/jarvis.git
git push -u origin main
echo PUSH_EXIT=%ERRORLEVEL%
echo === VERIF ===
gh repo view MaxLananas/jarvis --json visibility,url
gh api repos/MaxLananas/jarvis --jq ".default_branch + " " + (.size|tostring) + " KB" "
git ls-files | find /c /v ""
git log --oneline -1
git status --porcelain | find /c /v ""
echo ALLDONE
