@echo off
setlocal
set "HANDS_LIGHT_ROOT=%~dp0.."
set "HANDS_LIGHT_DATA_DIR=%HANDS_LIGHT_ROOT%\data"
set "HANDS_LIGHT_EXE="
set /p "HANDS_LIGHT_EXE="<"%HANDS_LIGHT_ROOT%\active-path.txt"
if not defined HANDS_LIGHT_EXE (
  >&2 echo Hands-Light active-path.txt is missing or empty.
  exit /b 2
)
"%HANDS_LIGHT_ROOT%\%HANDS_LIGHT_EXE%" %*
exit /b %ERRORLEVEL%

