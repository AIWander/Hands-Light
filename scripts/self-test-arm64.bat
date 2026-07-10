@echo off
setlocal
set "TARGET=aarch64-pc-windows-msvc"
set "CARGO_TARGET_DIR=C:\temp\rust-build-staged\hands-light-arm64"
set "HANDS_LIGHT_EXPECT_TARGET=%TARGET%"
set "HANDS_LIGHT_DATA_DIR=%TEMP%\hands-light-self-test-arm64-%RANDOM%-%RANDOM%"
"%CARGO_TARGET_DIR%\%TARGET%\release\hands-light.exe" self-test
exit /b %ERRORLEVEL%

