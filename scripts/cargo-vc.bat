@echo off
rem Lance Cargo avec l'environnement MSVC charge (vcvars64), pour les shells minimalistes
rem (tels que ceux des jobs d'execution distante, qui n'heritent pas du PATH de developpement).
rem Usage : scripts\cargo-vc.bat check --workspace   /   scripts\cargo-vc.bat test -p proxtrace-core
call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" >nul
cargo %*
exit /b %ERRORLEVEL%
