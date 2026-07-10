[CmdletBinding()]
param(
    [string]$SourceRoot,
    [string]$OutputDirectory
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ([string]::IsNullOrWhiteSpace($SourceRoot)) {
    $SourceRoot = Split-Path -Parent $PSScriptRoot
}
if ([string]::IsNullOrWhiteSpace($OutputDirectory)) {
    $OutputDirectory = Join-Path $SourceRoot 'dist\installer'
}

$version = '0.1.0'
$target = 'aarch64-pc-windows-msvc'
$expectedMachine = 0xAA64
$serverSource = Join-Path $SourceRoot 'dist\aarch64-pc-windows-msvc\hands-light.exe.new'
$fixtureSource = Join-Path $SourceRoot 'dist\aarch64-pc-windows-msvc\hands-light-fixture.exe.new'
$output = Join-Path $OutputDirectory "Hands-Light-$version-$target-offline.zip"

function Get-Sha256([string]$Path) {
    $stream = [System.IO.File]::OpenRead($Path)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        return [System.BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-', '')
    }
    finally {
        $sha.Dispose()
        $stream.Dispose()
    }
}

function Get-PeMachine([string]$Path) {
    $stream = [System.IO.File]::OpenRead($Path)
    try {
        $reader = [System.IO.BinaryReader]::new($stream)
        if ($reader.ReadUInt16() -ne 0x5A4D) { throw "Missing MZ header: $Path" }
        $stream.Position = 0x3C
        $peOffset = $reader.ReadUInt32()
        $stream.Position = $peOffset
        if ($reader.ReadUInt32() -ne 0x00004550) { throw "Missing PE signature: $Path" }
        return $reader.ReadUInt16()
    }
    finally { $stream.Dispose() }
}

foreach ($source in @($serverSource, $fixtureSource)) {
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) { throw "Required staged source is missing: $source" }
    if ((Get-PeMachine $source) -ne $expectedMachine) { throw "Staged source is not PE ARM64: $source" }
}

[System.IO.Directory]::CreateDirectory($OutputDirectory) | Out-Null
if (Test-Path -LiteralPath $output) {
    $stamp = [DateTime]::Now.ToString('yyyyMMdd_HHmmss')
    $backup = "C:\CPC\backups\$([System.IO.Path]::GetFileName($output)).pre_installer_rebuild_$stamp"
    Copy-Item -LiteralPath $output -Destination $backup
    (Get-Item -LiteralPath $backup).LastWriteTime = Get-Date
}

$staging = Join-Path $env:TEMP "hands-light-installer-$([Guid]::NewGuid().ToString('N'))"
try {
    [System.IO.Directory]::CreateDirectory((Join-Path $staging 'payload')) | Out-Null
    [System.IO.Directory]::CreateDirectory((Join-Path $staging 'launcher')) | Out-Null
    Copy-Item -LiteralPath $serverSource -Destination (Join-Path $staging 'payload\hands-light.exe')
    Copy-Item -LiteralPath $fixtureSource -Destination (Join-Path $staging 'payload\hands-light-fixture.exe')
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Setup-HandsLight.ps1') -Destination (Join-Path $staging 'Setup-HandsLight.ps1')
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'launcher\hands-light-task.cmd') -Destination (Join-Path $staging 'launcher\hands-light-task.cmd')
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'bundle\install.cmd') -Destination (Join-Path $staging 'install.cmd')
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'bundle\uninstall.cmd') -Destination (Join-Path $staging 'uninstall.cmd')
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'bundle\restore-last-uninstall.cmd') -Destination (Join-Path $staging 'restore-last-uninstall.cmd')
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'bundle\verify.cmd') -Destination (Join-Path $staging 'verify.cmd')
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Probe-InstalledMcp.ps1') -Destination (Join-Path $staging 'Probe-InstalledMcp.ps1')
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'bundle\probe-mcp.cmd') -Destination (Join-Path $staging 'probe-mcp.cmd')
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'README.txt') -Destination (Join-Path $staging 'README.txt')

    $files = @(
        [ordered]@{
            path = 'payload\hands-light.exe'
            install_name = 'hands-light.exe'
            role = 'server'
            kind = 'pe'
            sha256 = Get-Sha256 $serverSource
            bytes = (Get-Item -LiteralPath $serverSource).Length
        },
        [ordered]@{
            path = 'payload\hands-light-fixture.exe'
            install_name = 'hands-light-fixture.exe'
            role = 'fixture'
            kind = 'pe'
            sha256 = Get-Sha256 $fixtureSource
            bytes = (Get-Item -LiteralPath $fixtureSource).Length
        }
    )
    $manifest = [ordered]@{
        schema_version = 1
        product = 'Hands-Light'
        version = $version
        target = $target
        pe_machine = $expectedMachine
        built_at = [DateTimeOffset]::Now.ToString('o')
        source_kind = 'locally_staged_release_binaries'
        files = $files
    }
    [System.IO.File]::WriteAllText(
        (Join-Path $staging 'payload\manifest.json'),
        (($manifest | ConvertTo-Json -Depth 8) + [Environment]::NewLine),
        [System.Text.UTF8Encoding]::new($false)
    )

    if (Test-Path -LiteralPath $output) { Remove-Item -LiteralPath $output -Force }
    Compress-Archive -Path (Join-Path $staging '*') -DestinationPath $output -CompressionLevel Optimal
    [ordered]@{
        artifact = $output
        sha256 = Get-Sha256 $output
        bytes = (Get-Item -LiteralPath $output).Length
        target = $target
        source_server_sha256 = $files[0].sha256
        source_fixture_sha256 = $files[1].sha256
    } | ConvertTo-Json
}
finally {
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
}
