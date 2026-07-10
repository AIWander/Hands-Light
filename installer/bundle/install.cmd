@echo off
setlocal
if /i "%~1"=="/quiet" (
  powershell.exe -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "%~dp0Setup-HandsLight.ps1" -Action Install -Quiet
  exit /b %ERRORLEVEL%
)
powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0Setup-HandsLight.ps1" -Action Install
set "RC=%ERRORLEVEL%"
echo.
if "%RC%"=="0" (echo Hands-Light installed successfully.) else (echo Hands-Light installation failed with exit code %RC%.)
pause
exit /b %RC%

