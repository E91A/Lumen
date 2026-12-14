@echo off
setlocal
pushd "%~dp0" || exit /b 1
where.exe python.exe >nul 2>nul
if errorlevel 1 (
    py -3 tools\launch.py
) else (
    python tools\launch.py
)
set "result=%errorlevel%"
popd
if not "%result%"=="0" pause
exit /b %result%
