Hands-Light offline ARM64 installer
===================================

Run install.cmd to install for the current Windows user. Use install.cmd /quiet
for noninteractive setup. The default install root is:

  %LOCALAPPDATA%\CPC\Hands-Light

The stable server launcher path is:

  %LOCALAPPDATA%\CPC\Hands-Light\bin\hands-light-task.cmd

The launcher sets HANDS_LIGHT_DATA_DIR to the dedicated writable data directory
under the installation root. It does not modify PATH and does not create or
change scheduled tasks. Hands-Light is a stdio MCP server: starting this path by
itself does not execute a workflow. A scheduled task must launch an MCP client or
runner that starts this launcher and exchanges JSON-RPC over standard input and
output. probe-mcp.cmd is a verified example of that transport contract; it sends
initialize, tools/list, and tools/call health.

For UI automation, configure a task as "Run only when user is logged on". A
noninteractive or locked Windows session cannot provide a usable desktop.

uninstall.cmd moves installed program/control files into a reversible snapshot
and preserves runtime data. restore-last-uninstall.cmd restores that snapshot.
verify.cmd reports the active file, SHA-256, and PE architecture.
probe-mcp.cmd verifies the installed launcher through a real MCP exchange.

Advanced actions:

  powershell.exe -NoProfile -ExecutionPolicy Bypass -File Setup-HandsLight.ps1 -Action Status
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File Setup-HandsLight.ps1 -Action Rollback
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File Setup-HandsLight.ps1 -Action Uninstall
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File Setup-HandsLight.ps1 -Action RestoreUninstall
