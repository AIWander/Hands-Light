@echo off
setlocal
set "CARGO_TARGET_DIR=C:\temp\rust-build-staged\hands-light-x64"
set "HANDS_LIGHT_EXPECT_TARGET=x86_64-pc-windows-msvc"
set "HANDS_LIGHT_DATA_DIR=%TEMP%\hands-light-self-test-x64-%RANDOM%-%RANDOM%"
"%CARGO_TARGET_DIR%\x86_64-pc-windows-msvc\release\hands-light.exe" self-test
exit /b %ERRORLEVEL%
