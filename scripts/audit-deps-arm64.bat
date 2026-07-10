@echo off
setlocal
set "TARGET=aarch64-pc-windows-msvc"
set "CARGO_TARGET_DIR=C:\temp\rust-build-staged\hands-light-arm64"
set "TREE=%TEMP%\hands-light-cargo-tree-arm64.txt"
cargo tree --workspace --locked --target %TARGET% > "%TREE%"
if errorlevel 1 exit /b %ERRORLEVEL%
findstr /I /C:"chromiumoxide" /C:"browser-mcp" /C:"reqwest" /C:"keyring" /C:"workflow" /C:"playwright" "%TREE%" >nul
if not errorlevel 1 (
  echo FAIL forbidden dependency found in %TREE%
  findstr /I /C:"chromiumoxide" /C:"browser-mcp" /C:"reqwest" /C:"keyring" /C:"workflow" /C:"playwright" "%TREE%"
  exit /b 1
)
echo PASS no browser network credential or Workflow dependency in ARM64 Cargo tree
exit /b 0

