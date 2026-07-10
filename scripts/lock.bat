@echo off
setlocal
set "CARGO_TARGET_DIR=C:\temp\rust-build-staged\hands-light-x64"
cargo generate-lockfile
exit /b %ERRORLEVEL%
