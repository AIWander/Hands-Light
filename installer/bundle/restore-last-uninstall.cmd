@echo off
setlocal
if /i "%~1"=="/quiet" (
  powershell.exe -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "%~dp0Setup-HandsLight.ps1" -Action RestoreUninstall -Quiet
  exit /b %ERRORLEVEL%
)
powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0Setup-HandsLight.ps1" -Action RestoreUninstall
set "RC=%ERRORLEVEL%"
echo.
if "%RC%"=="0" (echo Hands-Light restored.) else (echo Hands-Light restore failed with exit code %RC%.)
pause
exit /b %RC%

