@echo off
setlocal
set "CARGO_TARGET_DIR=C:\temp\rust-build-staged\hands-light-x64"
cargo fmt --all -- --check
if errorlevel 1 exit /b %ERRORLEVEL%
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
exit /b %ERRORLEVEL%
