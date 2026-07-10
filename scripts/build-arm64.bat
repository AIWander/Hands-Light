@echo off
setlocal
set "TARGET=aarch64-pc-windows-msvc"
set "CARGO_TARGET_DIR=C:\temp\rust-build-staged\hands-light-arm64"
cargo build --workspace --locked --release --target %TARGET%
if errorlevel 1 exit /b %ERRORLEVEL%
if not exist "dist\%TARGET%" mkdir "dist\%TARGET%"
copy /Y "%CARGO_TARGET_DIR%\%TARGET%\release\hands-light.exe" "dist\%TARGET%\hands-light.exe.new" >nul
if errorlevel 1 exit /b %ERRORLEVEL%
copy /Y "%CARGO_TARGET_DIR%\%TARGET%\release\hands-light-fixture.exe" "dist\%TARGET%\hands-light-fixture.exe.new" >nul
exit /b %ERRORLEVEL%

