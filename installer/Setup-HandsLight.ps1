[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [ValidateSet('Install', 'Status', 'Rollback', 'Uninstall', 'RestoreUninstall')]
    [string]$Action = 'Install',

    [string]$InstallRoot = (Join-Path $env:LOCALAPPDATA 'CPC\Hands-Light'),

    [string]$Snapshot,

    [switch]$Quiet
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$ExpectedMachine = 0xAA64
$ExpectedTarget = 'aarch64-pc-windows-msvc'
$BundleRoot = $PSScriptRoot
$ManifestPath = Join-Path $BundleRoot 'payload\manifest.json'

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
        if ($stream.Length -lt 64) { throw "PE file is too small: $Path" }
        $reader = [System.IO.BinaryReader]::new($stream)
        if ($reader.ReadUInt16() -ne 0x5A4D) { throw "Missing MZ header: $Path" }
        $stream.Position = 0x3C
        $peOffset = $reader.ReadUInt32()
        if ($peOffset + 6 -gt $stream.Length) { throw "Invalid PE offset: $Path" }
        $stream.Position = $peOffset
        if ($reader.ReadUInt32() -ne 0x00004550) { throw "Missing PE signature: $Path" }
        return $reader.ReadUInt16()
    }
    finally {
        $stream.Dispose()
    }
}

function Assert-SafeInstallRoot([string]$Path) {
    $full = [System.IO.Path]::GetFullPath($Path).TrimEnd('\')
    $forbidden = [System.IO.Path]::GetFullPath('C:\CPC\servers').TrimEnd('\')
    if ($full.Equals($forbidden, [System.StringComparison]::OrdinalIgnoreCase) -or
        $full.StartsWith($forbidden + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
        throw 'Hands-Light installer will never write under C:\CPC\servers.'
    }
    return $full
}

function Read-Json([string]$Path) {
    return Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json
}

function Write-AtomicText([string]$Path, [string]$Text) {
    $parent = Split-Path -Parent $Path
    [System.IO.Directory]::CreateDirectory($parent) | Out-Null
    $temp = "$Path.tmp.$([Guid]::NewGuid().ToString('N'))"
    [System.IO.File]::WriteAllText($temp, $Text, [System.Text.UTF8Encoding]::new($false))
    Move-Item -LiteralPath $temp -Destination $Path -Force
}

function Copy-ForBackup([string]$Path, [string]$BackupRoot, [string]$Root) {
    if (-not (Test-Path -LiteralPath $Path)) { return }
    [System.IO.Directory]::CreateDirectory($BackupRoot) | Out-Null
    $relative = $Path.Substring($Root.Length).TrimStart('\').Replace('\', '__')
    Copy-Item -LiteralPath $Path -Destination (Join-Path $BackupRoot $relative) -Force
}

function Get-VerifiedManifest {
    if (-not (Test-Path -LiteralPath $ManifestPath)) {
        throw "Bundle manifest missing: $ManifestPath"
    }
    $manifest = Read-Json $ManifestPath
    if ($manifest.schema_version -ne 1 -or $manifest.product -ne 'Hands-Light') {
        throw 'Unsupported Hands-Light bundle manifest.'
    }
    if ($manifest.target -ne $ExpectedTarget -or [int]$manifest.pe_machine -ne $ExpectedMachine) {
        throw "Bundle is not ARM64 ($ExpectedTarget / PE 0xAA64)."
    }
    foreach ($file in $manifest.files) {
        $relative = [string]$file.path
        if ([System.IO.Path]::IsPathRooted($relative) -or $relative.Contains('..')) {
            throw "Unsafe manifest path: $relative"
        }
        $installName = [string]$file.install_name
        if ([System.IO.Path]::IsPathRooted($installName) -or $installName.Contains('..') -or
            $installName.Contains('\') -or $installName.Contains('/')) {
            throw "Unsafe install name: $installName"
        }
        $source = Join-Path $BundleRoot $relative
        if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
            throw "Bundle payload missing: $relative"
        }
        if ((Get-Sha256 $source) -ne ([string]$file.sha256).ToUpperInvariant()) {
            throw "SHA-256 mismatch: $relative"
        }
        if ((Get-Item -LiteralPath $source).Length -ne [long]$file.bytes) {
            throw "Byte-length mismatch: $relative"
        }
        if ($file.kind -eq 'pe' -and (Get-PeMachine $source) -ne $ExpectedMachine) {
            throw "Payload is not PE ARM64: $relative"
        }
    }
    return $manifest
}

function Get-Status([string]$Root) {
    $activePath = Join-Path $Root 'active.json'
    if (-not (Test-Path -LiteralPath $activePath)) {
        return [ordered]@{
            status = 'not_installed'
            install_root = $Root
            launcher = (Join-Path $Root 'bin\hands-light-task.cmd')
        }
    }
    $active = Read-Json $activePath
    $exe = Join-Path $Root ([string]$active.executable)
    $installedHash = if (Test-Path -LiteralPath $exe) { Get-Sha256 $exe } else { $null }
    $machine = if (Test-Path -LiteralPath $exe) { '0x{0:X4}' -f (Get-PeMachine $exe) } else { $null }
    return [ordered]@{
        status = if ($installedHash -eq ([string]$active.sha256).ToUpperInvariant() -and $machine -eq '0xAA64') { 'installed_verified' } else { 'installed_invalid' }
        install_root = $Root
        version_id = $active.version_id
        executable = $exe
        sha256 = $installedHash
        pe_machine = $machine
        launcher = (Join-Path $Root 'bin\hands-light-task.cmd')
        data_root = (Join-Path $Root 'data')
    }
}

function Install-HandsLight([string]$Root) {
    $manifest = Get-VerifiedManifest
    [System.IO.Directory]::CreateDirectory($Root) | Out-Null
    [System.IO.Directory]::CreateDirectory((Join-Path $Root 'versions')) | Out-Null
    [System.IO.Directory]::CreateDirectory((Join-Path $Root 'data')) | Out-Null
    [System.IO.Directory]::CreateDirectory((Join-Path $Root 'backups')) | Out-Null

    $server = $manifest.files | Where-Object { $_.role -eq 'server' }
    if (@($server).Count -ne 1) { throw 'Manifest must contain exactly one server payload.' }
    $hashPrefix = ([string]$server.sha256).Substring(0, 12).ToLowerInvariant()
    $versionId = "$($manifest.version)-arm64-$hashPrefix"
    $versionDir = Join-Path $Root "versions\$versionId"
    $staging = Join-Path $Root ".install-staging-$([Guid]::NewGuid().ToString('N'))"
    $backup = Join-Path $Root "backups\$([DateTime]::Now.ToString('yyyyMMdd_HHmmss_fff'))"

    try {
        [System.IO.Directory]::CreateDirectory($staging) | Out-Null
        foreach ($file in $manifest.files) {
            $source = Join-Path $BundleRoot ([string]$file.path)
            $destination = Join-Path $staging ([string]$file.install_name)
            Copy-Item -LiteralPath $source -Destination $destination
            if ((Get-Sha256 $destination) -ne ([string]$file.sha256).ToUpperInvariant()) {
                throw "Staged SHA-256 mismatch: $($file.install_name)"
            }
            if ($file.kind -eq 'pe' -and (Get-PeMachine $destination) -ne $ExpectedMachine) {
                throw "Staged file is not ARM64: $($file.install_name)"
            }
        }
        Copy-Item -LiteralPath $ManifestPath -Destination (Join-Path $staging 'manifest.json')

        if (Test-Path -LiteralPath $versionDir) {
            foreach ($file in $manifest.files) {
                $existing = Join-Path $versionDir ([string]$file.install_name)
                if (-not (Test-Path -LiteralPath $existing) -or (Get-Sha256 $existing) -ne ([string]$file.sha256).ToUpperInvariant()) {
                    throw "Existing immutable version is damaged: $versionDir"
                }
            }
            Remove-Item -LiteralPath $staging -Recurse -Force
        }
        else {
            Move-Item -LiteralPath $staging -Destination $versionDir
        }

        $controlled = @(
            (Join-Path $Root 'active.json'),
            (Join-Path $Root 'active-path.txt'),
            (Join-Path $Root 'install-receipt.json'),
            (Join-Path $Root 'bin\hands-light-task.cmd')
        )
        foreach ($path in $controlled) { Copy-ForBackup $path $backup $Root }

        [System.IO.Directory]::CreateDirectory((Join-Path $Root 'bin')) | Out-Null
        Copy-Item -LiteralPath (Join-Path $BundleRoot 'launcher\hands-light-task.cmd') -Destination (Join-Path $Root 'bin\hands-light-task.cmd') -Force

        $relativeExe = "versions\$versionId\hands-light.exe"
        Write-AtomicText (Join-Path $Root 'active-path.txt') ($relativeExe + [Environment]::NewLine)
        $active = [ordered]@{
            schema_version = 1
            product = 'Hands-Light'
            version = [string]$manifest.version
            version_id = $versionId
            target = $ExpectedTarget
            executable = $relativeExe
            sha256 = ([string]$server.sha256).ToUpperInvariant()
            activated_at = [DateTimeOffset]::Now.ToString('o')
        }
        Write-AtomicText (Join-Path $Root 'active.json') (($active | ConvertTo-Json -Depth 6) + [Environment]::NewLine)
        $receipt = [ordered]@{
            schema_version = 1
            manifest_sha256 = Get-Sha256 $ManifestPath
            installed_at = [DateTimeOffset]::Now.ToString('o')
            install_root = $Root
            launcher = (Join-Path $Root 'bin\hands-light-task.cmd')
            data_root = (Join-Path $Root 'data')
        }
        Write-AtomicText (Join-Path $Root 'install-receipt.json') (($receipt | ConvertTo-Json -Depth 6) + [Environment]::NewLine)

        $status = Get-Status $Root
        if ($status.status -ne 'installed_verified') { throw 'Post-install verification failed.' }
        return $status
    }
    catch {
        if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
        throw
    }
}

function Rollback-HandsLight([string]$Root) {
    $backupRoot = Join-Path $Root 'backups'
    $candidate = Get-ChildItem -LiteralPath $backupRoot -Directory -ErrorAction SilentlyContinue |
        Sort-Object Name -Descending |
        Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'active.json') } |
        Select-Object -First 1
    if (-not $candidate) { throw 'No prior activation is available for rollback.' }
    $prior = Read-Json (Join-Path $candidate.FullName 'active.json')
    $priorExe = Join-Path $Root ([string]$prior.executable)
    if (-not (Test-Path -LiteralPath $priorExe) -or (Get-Sha256 $priorExe) -ne ([string]$prior.sha256).ToUpperInvariant()) {
        throw 'Rollback target is missing or does not match its recorded SHA-256.'
    }
    $currentBackup = Join-Path $backupRoot "pre_rollback_$([DateTime]::Now.ToString('yyyyMMdd_HHmmss_fff'))"
    Copy-ForBackup (Join-Path $Root 'active.json') $currentBackup $Root
    Copy-ForBackup (Join-Path $Root 'active-path.txt') $currentBackup $Root
    Copy-Item -LiteralPath (Join-Path $candidate.FullName 'active.json') -Destination (Join-Path $Root 'active.json') -Force
    Write-AtomicText (Join-Path $Root 'active-path.txt') (([string]$prior.executable) + [Environment]::NewLine)
    return Get-Status $Root
}

function Uninstall-HandsLight([string]$Root) {
    $items = @('active.json', 'active-path.txt', 'install-receipt.json', 'bin', 'versions')
    $present = @($items | Where-Object { Test-Path -LiteralPath (Join-Path $Root $_) })
    if ($present.Count -eq 0) { return Get-Status $Root }
    $snapshotId = [DateTime]::Now.ToString('yyyyMMdd_HHmmss_fff')
    $snapshotRoot = Join-Path $Root "uninstalled\$snapshotId"
    [System.IO.Directory]::CreateDirectory($snapshotRoot) | Out-Null
    foreach ($item in $present) {
        Move-Item -LiteralPath (Join-Path $Root $item) -Destination (Join-Path $snapshotRoot $item)
    }
    $metadata = [ordered]@{
        schema_version = 1
        snapshot_id = $snapshotId
        uninstalled_at = [DateTimeOffset]::Now.ToString('o')
        preserved_data_root = (Join-Path $Root 'data')
        items = $present
    }
    Write-AtomicText (Join-Path $snapshotRoot 'snapshot.json') (($metadata | ConvertTo-Json -Depth 6) + [Environment]::NewLine)
    return [ordered]@{
        status = 'uninstalled_reversibly'
        install_root = $Root
        snapshot_id = $snapshotId
        snapshot_root = $snapshotRoot
        data_preserved = $true
    }
}

function Restore-Uninstall([string]$Root, [string]$RequestedSnapshot) {
    $uninstalled = Join-Path $Root 'uninstalled'
    $candidate = if ($RequestedSnapshot) {
        Get-Item -LiteralPath (Join-Path $uninstalled $RequestedSnapshot) -ErrorAction Stop
    }
    else {
        Get-ChildItem -LiteralPath $uninstalled -Directory -ErrorAction Stop | Sort-Object Name -Descending | Select-Object -First 1
    }
    if (-not $candidate) { throw 'No uninstall snapshot is available.' }
    $metadata = Read-Json (Join-Path $candidate.FullName 'snapshot.json')
    foreach ($item in $metadata.items) {
        $destination = Join-Path $Root ([string]$item)
        if (Test-Path -LiteralPath $destination) { throw "Restore would overwrite current path: $destination" }
    }
    foreach ($item in $metadata.items) {
        Move-Item -LiteralPath (Join-Path $candidate.FullName ([string]$item)) -Destination (Join-Path $Root ([string]$item))
    }
    return Get-Status $Root
}

try {
    $InstallRoot = Assert-SafeInstallRoot $InstallRoot
    $result = switch ($Action) {
        'Install' { Install-HandsLight $InstallRoot }
        'Status' { Get-Status $InstallRoot }
        'Rollback' { Rollback-HandsLight $InstallRoot }
        'Uninstall' { Uninstall-HandsLight $InstallRoot }
        'RestoreUninstall' { Restore-Uninstall $InstallRoot $Snapshot }
    }

    if ($Quiet) {
        $result | ConvertTo-Json -Depth 8 -Compress
    }
    else {
        $result | ConvertTo-Json -Depth 8
    }
    exit 0
}
catch {
    [Console]::Error.WriteLine("Hands-Light setup failed: $($_.Exception.Message)")
    exit 1
}
