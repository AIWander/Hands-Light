@echo off
setlocal
set "TARGET=aarch64-pc-windows-msvc"
set "CARGO_TARGET_DIR=C:\temp\rust-build-staged\hands-light-arm64"
cargo test --workspace --locked --target %TARGET%
exit /b %ERRORLEVEL%

