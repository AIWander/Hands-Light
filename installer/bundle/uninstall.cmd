@echo off
setlocal
if /i "%~1"=="/quiet" (
  powershell.exe -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "%~dp0Setup-HandsLight.ps1" -Action Uninstall -Quiet
  exit /b %ERRORLEVEL%
)
powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0Setup-HandsLight.ps1" -Action Uninstall
set "RC=%ERRORLEVEL%"
echo.
if "%RC%"=="0" (echo Hands-Light uninstalled; runtime data was preserved.) else (echo Hands-Light uninstall failed with exit code %RC%.)
pause
exit /b %RC%

