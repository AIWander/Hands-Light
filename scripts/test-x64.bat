@echo off
setlocal
set "CARGO_TARGET_DIR=C:\temp\rust-build-staged\hands-light-x64"
cargo test --workspace --locked --target x86_64-pc-windows-msvc
exit /b %ERRORLEVEL%
