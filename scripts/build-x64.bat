@echo off
setlocal
set "CARGO_TARGET_DIR=C:\temp\rust-build-staged\hands-light-x64"
cargo build --workspace --locked --release --target x86_64-pc-windows-msvc
if errorlevel 1 exit /b %ERRORLEVEL%
if not exist "dist\x86_64-pc-windows-msvc" mkdir "dist\x86_64-pc-windows-msvc"
copy /Y "%CARGO_TARGET_DIR%\x86_64-pc-windows-msvc\release\hands-light.exe" "dist\x86_64-pc-windows-msvc\hands-light.exe.new" >nul
if errorlevel 1 exit /b %ERRORLEVEL%
copy /Y "%CARGO_TARGET_DIR%\x86_64-pc-windows-msvc\release\hands-light-fixture.exe" "dist\x86_64-pc-windows-msvc\hands-light-fixture.exe.new" >nul
exit /b %ERRORLEVEL%
