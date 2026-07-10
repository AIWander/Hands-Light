# Local ARM64 installer

Hands-Light is packaged as a manifest-verified offline PowerShell ZIP bundle. This
format needs no network access, administrator elevation, persistent signing
certificate, PATH mutation, or MSIX trust change. The installer rejects any
payload whose recorded SHA-256, byte length, or PE ARM64 machine type does not
match its manifest.

Build it from the staged ARM64 release binaries:

```bat
installer\build-installer.bat
```

The artifact is written to
`dist\installer\Hands-Light-0.1.0-aarch64-pc-windows-msvc-offline.zip`.
Extract it, then run `install.cmd`. `install.cmd /quiet` is the noninteractive
form. Installation is per-user at `%LOCALAPPDATA%\CPC\Hands-Light`.

The stable MCP server launcher is:

```text
%LOCALAPPDATA%\CPC\Hands-Light\bin\hands-light-task.cmd
```

The launcher resolves the immutable active version and sets
`HANDS_LIGHT_DATA_DIR=%LOCALAPPDATA%\CPC\Hands-Light\data`. It preserves the
child process's standard input/output, so it can host the MCP JSON-lines server.

Hands-Light is a **stdio MCP server**, not a scheduler or workflow runner.
Launching the CMD file naked from Task Scheduler only starts a server waiting for
input; it does not perform a scheduled action. A scheduled task must invoke an
MCP client/runner that starts this launcher and sends JSON-RPC, or explicitly pipe
JSON-RPC into it. `probe-mcp.cmd` is the included verified transport example: it
sends `initialize`, `tools/list`, and `tools/call health` through the stable
launcher and validates the ARM64 response. Hands-Light does not create, edit, or
run Windows scheduled tasks itself.

Any task performing desktop automation must use **Run only when user is logged
on**. Windows does not expose an interactive UI desktop to a locked or
noninteractive scheduled session.

`uninstall.cmd` is reversible: it moves program and activation files into an
uninstall snapshot while preserving the data directory.
`restore-last-uninstall.cmd` restores the newest snapshot. `Setup-HandsLight.ps1
-Action Rollback` switches to the most recent valid prior activation when one
exists.

The installer never writes to `C:\CPC\servers` and explicitly rejects that path.
