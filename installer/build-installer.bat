@echo off
setlocal
powershell.exe -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "%~dp0Build-Installer.ps1"
exit /b %ERRORLEVEL%

