[CmdletBinding()]
param(
    [string]$InstallRoot = (Join-Path $env:LOCALAPPDATA 'CPC\Hands-Light')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$launcher = Join-Path $InstallRoot 'bin\hands-light-task.cmd'
if (-not (Test-Path -LiteralPath $launcher -PathType Leaf)) {
    throw "Stable launcher missing: $launcher"
}

$quotedLauncher = '"' + $launcher.Replace('"', '""') + '"'
$start = [System.Diagnostics.ProcessStartInfo]::new()
$start.FileName = $env:ComSpec
$start.Arguments = "/d /s /c `"$quotedLauncher`""
$start.WorkingDirectory = $InstallRoot
$start.UseShellExecute = $false
$start.CreateNoWindow = $true
$start.RedirectStandardInput = $true
$start.RedirectStandardOutput = $true
$start.RedirectStandardError = $true
$process = [System.Diagnostics.Process]::new()
$process.StartInfo = $start

try {
    if (-not $process.Start()) { throw 'Failed to start the installed launcher.' }
    $requests = @(
        '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"hands-light-installer-probe","version":"1"}}}',
        '{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}',
        '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"health","arguments":{}}}'
    )
    $responses = @()
    foreach ($request in $requests) {
        $process.StandardInput.WriteLine($request)
        $process.StandardInput.Flush()
        $line = $process.StandardOutput.ReadLine()
        if ([string]::IsNullOrWhiteSpace($line)) {
            $errorText = $process.StandardError.ReadToEnd()
            throw "MCP server returned no response. stderr: $errorText"
        }
        $responses += ($line | ConvertFrom-Json)
    }
    $process.StandardInput.Close()
    if (-not $process.WaitForExit(10000)) {
        $process.Kill()
        throw 'Installed MCP server did not exit after stdin closed.'
    }
    if ($process.ExitCode -ne 0) {
        throw "Installed MCP server exited $($process.ExitCode): $($process.StandardError.ReadToEnd())"
    }

    if ($responses[0].id -ne 1 -or $responses[0].result.serverInfo.name -ne 'hands-light') {
        throw 'initialize response validation failed.'
    }
    $tools = @($responses[1].result.tools)
    if ($responses[1].id -ne 2 -or $tools.Count -ne 10) {
        throw "tools/list response validation failed; expected 10 tools, got $($tools.Count)."
    }
    $healthText = [string]$responses[2].result.content[0].text
    $health = $healthText | ConvertFrom-Json
    if ($responses[2].id -ne 3 -or $health.architecture -ne 'aarch64' -or $health.target -ne 'aarch64-pc-windows-msvc') {
        throw 'health response did not prove the installed ARM64 target.'
    }
    [ordered]@{
        status = 'pass'
        launcher = $launcher
        initialize = $responses[0].result.serverInfo
        tool_count = $tools.Count
        health = $health
    } | ConvertTo-Json -Depth 10
}
finally {
    if (-not $process.HasExited) {
        try { $process.Kill() } catch { }
    }
    $process.Dispose()
}

