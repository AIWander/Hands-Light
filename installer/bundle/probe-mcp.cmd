@echo off
setlocal
powershell.exe -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "%~dp0Probe-InstalledMcp.ps1"
exit /b %ERRORLEVEL%
