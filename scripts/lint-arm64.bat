@echo off
setlocal
set "TARGET=aarch64-pc-windows-msvc"
set "CARGO_TARGET_DIR=C:\temp\rust-build-staged\hands-light-arm64"
cargo fmt --all -- --check
if errorlevel 1 exit /b %ERRORLEVEL%
cargo clippy --workspace --all-targets --locked --target %TARGET% -- -D warnings
exit /b %ERRORLEVEL%

