@echo off
setlocal
cargo fmt --all
exit /b %ERRORLEVEL%
