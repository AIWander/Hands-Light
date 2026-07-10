@echo off
setlocal
powershell.exe -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "%~dp0Setup-HandsLight.ps1" -Action Status
exit /b %ERRORLEVEL%

