#requires -Version 5.1
<#
.SYNOPSIS
    RookieView silent-upgrade QA (default v0.1.4 -> v0.2.0): Per-User silent upgrade +
    AppMutex + config preservation, and
    portable whitelist swap with data/portable.flag untouched and .old cleanup.
.DESCRIPTION
    ASCII-only PowerShell 5.1/7 harness. Installs the supplied old-version setup silently into a
    temporary directory, upgrades to the new version with /CURRENTUSER + /CLOSEAPPLICATIONS +
    /RESTARTAPPLICATIONS, checks version/config/AppMutex presence, uninstalls, then runs the
    real rookieview-updater.exe against an old-version portable copy staged with new-version files.
    Never builds anything; restores any existing config.json in finally.
    Exit codes: 0 = PASS, 1 = FAIL.
#>
[CmdletBinding()]
param(
    [string]$OldVersion = '0.1.4',
    [string]$NewVersion = '0.2.0',
    [string]$OldSetupPath = 'dist\RookieView-v0.1.4-win-x64-setup.exe',
    [string]$SetupPath = 'dist\RookieView-v0.2.0-win-x64-setup.exe',
    [string]$OldPortableZip = 'dist\RookieView-v0.1.4-win-x64.zip',
    [string]$NewPortableZip = 'dist\RookieView-v0.2.0-win-x64.zip',
    [string]$OutFile = 'scripts/qa/out/v012-updater-and-installer.json',
    [ValidateRange(5000, 600000)][int]$TimeoutMs = 120000
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'common.ps1')

$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if ($OldVersion -notmatch '^\d+\.\d+\.\d+$' -or $NewVersion -notmatch '^\d+\.\d+\.\d+$') {
    throw "OldVersion and NewVersion must be dotted x.y.z versions (got '$OldVersion' -> '$NewVersion')."
}
$Checks = New-Object System.Collections.ArrayList
$FatalError = $null
$TempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('RookieView-v012-qa-' + [guid]::NewGuid().ToString('N'))
$InstallDir = Join-Path $TempRoot 'install'
$PortableDir = Join-Path $TempRoot 'portable'
$NewDir = Join-Path $TempRoot 'new-portable'
$ConfigPath = Join-Path $env:APPDATA 'RookieView\config.json'
$ConfigBackup = $null
$ConfigExistedBefore = $false
$InstallAttempted = $false
$UninstallerRan = $false
$CleanupPids = New-Object System.Collections.Generic.List[int]
$Evidence = [ordered]@{}

function Add-Check {
    param([string]$Id, [bool]$Pass, [string]$Detail)
    [void]$Checks.Add([ordered]@{ id = $Id; pass = $Pass; detail = $Detail })
}

function Complete-Check {
    param([string]$Id, [System.Collections.Generic.List[string]]$Failures, [string]$PassDetail)
    if ($Failures.Count -eq 0) {
        Add-Check -Id $Id -Pass $true -Detail $PassDetail
    } else {
        Add-Check -Id $Id -Pass $false -Detail ($Failures -join '; ')
    }
}

function Add-Failure {
    param([System.Collections.Generic.List[string]]$Failures, [string]$Message)
    [void]$Failures.Add($Message)
}

function Get-Sha256Hex {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $null }
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-BytesContainAscii {
    param([string]$Path, [string]$Needle)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $false }
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    $needleBytes = [System.Text.Encoding]::ASCII.GetBytes($Needle)
    if ($needleBytes.Length -eq 0 -or $bytes.Length -lt $needleBytes.Length) { return $false }
    $limit = $bytes.Length - $needleBytes.Length
    for ($i = 0; $i -le $limit; $i++) {
        if ($bytes[$i] -ne $needleBytes[0]) { continue }
        $matched = $true
        for ($j = 1; $j -lt $needleBytes.Length; $j++) {
            if ($bytes[$i + $j] -ne $needleBytes[$j]) { $matched = $false; break }
        }
        if ($matched) { return $true }
    }
    return $false
}

function Get-PeSubsystem {
    param([string]$Path)
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 0x100 -or $bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) { return -1 }
    $peOffset = [System.BitConverter]::ToInt32($bytes, 0x3C)
    if ($peOffset -lt 0 -or ($peOffset + 0x70) -ge $bytes.Length) { return -1 }
    if ($bytes[$peOffset] -ne 0x50 -or $bytes[$peOffset + 1] -ne 0x45 -or $bytes[$peOffset + 2] -ne 0 -or $bytes[$peOffset + 3] -ne 0) { return -1 }
    $optMagic = [System.BitConverter]::ToUInt16($bytes, $peOffset + 0x18)
    if ($optMagic -eq 0x20B) {
        return [System.BitConverter]::ToUInt16($bytes, $peOffset + 0x18 + 0x44)
    }
    return -1
}

function Invoke-ProcessWait {
    param([string]$FilePath, [string]$Arguments, [int]$TimeoutMs)
    $proc = Start-Process -FilePath $FilePath -ArgumentList $Arguments -PassThru -WindowStyle Hidden -ErrorAction Stop
    $exited = $proc.WaitForExit($TimeoutMs)
    $timedOut = (-not $exited)
    if ($timedOut) { try { $proc.Kill() } catch { } }
    $code = $null
    try { if ($proc.HasExited) { $code = $proc.ExitCode } } catch { }
    try { $proc.Dispose() } catch { }
    return [pscustomobject]@{ ExitCode = $code; TimedOut = $timedOut }
}

function Invoke-CliVersion {
    param([string]$CliPath, [int]$TimeoutMs)
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $CliPath
    $psi.Arguments = '--version'
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $psi.WorkingDirectory = Split-Path -Parent $CliPath
    $proc = New-Object System.Diagnostics.Process
    $proc.StartInfo = $psi
    [void]$proc.Start()
    $outTask = $proc.StandardOutput.ReadToEndAsync()
    $errTask = $proc.StandardError.ReadToEndAsync()
    $exited = $proc.WaitForExit($TimeoutMs)
    $timedOut = (-not $exited)
    if ($timedOut) { try { $proc.Kill() } catch { } }
    $stdout = ''
    $stderr = ''
    try { $stdout = [string]$outTask.Result } catch { }
    try { $stderr = [string]$errTask.Result } catch { }
    $code = $null
    try { if ($proc.HasExited) { $code = $proc.ExitCode } } catch { }
    try { $proc.Dispose() } catch { }
    return [pscustomobject]@{ ExitCode = $code; TimedOut = $timedOut; StdOut = $stdout.Trim(); StdErr = $stderr.Trim() }
}

function Wait-PathRemoved {
    param([string]$Path, [int]$TimeoutMs)
    $deadline = [DateTime]::UtcNow.AddMilliseconds($TimeoutMs)
    while ([DateTime]::UtcNow -lt $deadline) {
        if (-not (Test-Path -LiteralPath $Path)) { return $true }
        Start-Sleep -Milliseconds 150
    }
    return (-not (Test-Path -LiteralPath $Path))
}

function Wait-NewRookieViewProcess {
    param([string]$ExePathPrefix, [int[]]$ExistingIds, [int]$TimeoutMs)
    $deadline = [DateTime]::UtcNow.AddMilliseconds($TimeoutMs)
    while ([DateTime]::UtcNow -lt $deadline) {
        $procs = @(Get-Process -Name 'rookieview' -ErrorAction SilentlyContinue)
        foreach ($p in $procs) {
            if ($ExistingIds -contains $p.Id) { continue }
            try {
                if ($p.Path -and $p.Path.StartsWith($ExePathPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
                    return $p
                }
            } catch { }
        }
        Start-Sleep -Milliseconds 150
    }
    return $null
}

try {
    $OldSetup = Resolve-RepoPath $OldSetupPath $RepoRoot
    $NewSetup = Resolve-RepoPath $SetupPath $RepoRoot
    $OldZip = Resolve-RepoPath $OldPortableZip $RepoRoot
    $NewZip = Resolve-RepoPath $NewPortableZip $RepoRoot
    $OutPath = Resolve-RepoPath $OutFile $RepoRoot

    $InputFailures = New-Object System.Collections.Generic.List[string]
    foreach ($required in @($OldSetup, $NewSetup, $OldZip, $NewZip)) {
        if (-not (Test-Path -LiteralPath $required -PathType Leaf)) { Add-Failure -Failures $InputFailures -Message ('missing input: ' + $required) }
    }
    Complete-Check -Id 'inputs.present' -Failures $InputFailures -PassDetail 'old/new setup and portable zips present'
    if ($InputFailures.Count -gt 0) { throw 'required release artifacts are missing' }

    $ExistingRookie = @(Get-Process -Name 'rookieview' -ErrorAction SilentlyContinue)
    if ($ExistingRookie.Count -gt 0) { throw 'another RookieView process is running; close it before running this QA harness' }

    [void](New-Item -ItemType Directory -Path $TempRoot -Force)
    if (Test-Path -LiteralPath $ConfigPath -PathType Leaf) {
        $ConfigExistedBefore = $true
        $ConfigBackup = [System.IO.File]::ReadAllBytes($ConfigPath)
    }
    [void](New-Item -ItemType Directory -Path (Split-Path -Parent $ConfigPath) -Force)
    $sentinelConfig = '{"input_profile":"classic_zoom","update_auto_check":false,"v012_qa_marker":"preserve-me","future_unknown":{"keep":true}}'
    [System.IO.File]::WriteAllText($ConfigPath, $sentinelConfig, [System.Text.UTF8Encoding]::new($false))

    # 1) Install the old version silently Per-User into an isolated directory.
    $InstallAttempted = $true
    $oldArgs = '/CURRENTUSER /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DIR="' + $InstallDir + '"'
    $oldInstall = Invoke-ProcessWait -FilePath $OldSetup -Arguments $oldArgs -TimeoutMs $TimeoutMs
    $oldExe = Join-Path $InstallDir 'rookieview.exe'
    $oldCli = Join-Path $InstallDir 'rookieview-cli.exe'
    $failures = New-Object System.Collections.Generic.List[string]
    if ($oldInstall.TimedOut) { Add-Failure -Failures $failures -Message ('v' + $OldVersion + ' silent install timed out') }
    if ($oldInstall.ExitCode -ne 0) { Add-Failure -Failures $failures -Message ('v' + $OldVersion + ' install exit=' + [string]$oldInstall.ExitCode) }
    if (-not (Test-Path -LiteralPath $oldExe -PathType Leaf)) { Add-Failure -Failures $failures -Message ('v' + $OldVersion + ' rookieview.exe missing') }
    $oldCliVersion = Invoke-CliVersion -CliPath $oldCli -TimeoutMs 20000
    if ($oldCliVersion.TimedOut -or $oldCliVersion.ExitCode -ne 0 -or ($oldCliVersion.StdOut -ne ('RookieView ' + $OldVersion))) {
        Add-Failure -Failures $failures -Message ('v' + $OldVersion + ' cli version=[' + $oldCliVersion.StdOut + '] exit=' + [string]$oldCliVersion.ExitCode)
    }
    Complete-Check -Id 'install.v011_silent_per_user' -Failures $failures -PassDetail ('v' + $OldVersion + ' installed silently to ' + $InstallDir + '; cli=' + $oldCliVersion.StdOut)

    # 2) Silent upgrade to the new version with /CURRENTUSER + restart/close flags; config preserved.
    $newArgs = '/CURRENTUSER /VERYSILENT /SUPPRESSMSGBOXES /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS /RVPOSTUPDATE=1 /NORESTART /DIR="' + $InstallDir + '"'
    $upgrade = Invoke-ProcessWait -FilePath $NewSetup -Arguments $newArgs -TimeoutMs $TimeoutMs
    $relaunched = $null
    try { $relaunched = Wait-NewRookieViewProcess -ExePathPrefix $InstallDir -ExistingIds @() -TimeoutMs 15000 } catch { }
    if ($null -ne $relaunched) {
        [void]$CleanupPids.Add($relaunched.Id)
        $seenDeadline = [DateTime]::UtcNow.AddSeconds(8)
        while ([DateTime]::UtcNow -lt $seenDeadline) {
            $seenProbe = ''
            try { $seenProbe = [System.IO.File]::ReadAllText($ConfigPath) } catch { }
            if ($seenProbe -match ('"last_seen_version"\s*:\s*"' + [regex]::Escape($NewVersion) + '"')) { break }
            Start-Sleep -Milliseconds 200
        }
        Start-Sleep -Milliseconds 300
    }
    $failures = New-Object System.Collections.Generic.List[string]
    if ($upgrade.TimedOut) { Add-Failure -Failures $failures -Message ('v' + $NewVersion + ' upgrade timed out') }
    if ($upgrade.ExitCode -ne 0) { Add-Failure -Failures $failures -Message ('v' + $NewVersion + ' upgrade exit=' + [string]$upgrade.ExitCode) }
    if ($null -eq $relaunched) { Add-Failure -Failures $failures -Message 'installer did not relaunch RookieView from install dir after /RVPOSTUPDATE=1' }
    $newCliVersion = Invoke-CliVersion -CliPath $oldCli -TimeoutMs 20000
    if ($newCliVersion.TimedOut -or $newCliVersion.ExitCode -ne 0 -or ($newCliVersion.StdOut -ne ('RookieView ' + $NewVersion))) {
        Add-Failure -Failures $failures -Message ('v' + $NewVersion + ' cli version=[' + $newCliVersion.StdOut + '] exit=' + [string]$newCliVersion.ExitCode)
    }
    if (-not (Test-Path -LiteralPath (Join-Path $InstallDir 'unins000.exe') -PathType Leaf)) { Add-Failure -Failures $failures -Message 'unins000.exe missing after upgrade' }
    $configAfterUpgrade = ''
    try { $configAfterUpgrade = [System.IO.File]::ReadAllText($ConfigPath) } catch { }
    if ($configAfterUpgrade -notmatch 'v012_qa_marker') { Add-Failure -Failures $failures -Message 'config.json sentinel not preserved across upgrade' }
    if ($configAfterUpgrade -notmatch ('"last_seen_version"\s*:\s*"' + [regex]::Escape($NewVersion) + '"')) { Add-Failure -Failures $failures -Message ('relaunched app did not record last_seen_version ' + $NewVersion + ' on stable first frame') }
    if ($configAfterUpgrade -notmatch '"future_unknown"') { Add-Failure -Failures $failures -Message 'unknown config fields not preserved when relaunched app saved config' }
    if (-not (Get-BytesContainAscii -Path $oldExe -Needle 'RookieViewSingleMutex')) { Add-Failure -Failures $failures -Message ('installed v' + $NewVersion + ' exe does not contain AppMutex name') }
    if ($null -ne $relaunched) {
        try { Stop-Process -Id $relaunched.Id -Force -ErrorAction SilentlyContinue } catch { }
        Start-Sleep -Milliseconds 400
    }
    Complete-Check -Id 'install.v012_silent_upgrade_and_config_preserved' -Failures $failures -PassDetail ('upgraded v' + $OldVersion + ' -> v' + $NewVersion + ' in place with /CURRENTUSER /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS /RVPOSTUPDATE=1; installer relaunched app; cli=' + $newCliVersion.StdOut + '; config sentinel/unknown fields/last_seen_version preserved; AppMutex name present')

    # 3) Silent uninstall keeps user data (default), removes installed files.
    $unins = Join-Path $InstallDir 'unins000.exe'
    $uninsResult = $null
    if (Test-Path -LiteralPath $unins -PathType Leaf) {
        $uninsResult = Invoke-ProcessWait -FilePath $unins -Arguments '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -TimeoutMs $TimeoutMs
        $UninstallerRan = $true
    }
    $removed = Wait-PathRemoved -Path (Join-Path $InstallDir 'rookieview.exe') -TimeoutMs 20000
    $failures = New-Object System.Collections.Generic.List[string]
    if ($null -eq $uninsResult) { Add-Failure -Failures $failures -Message 'uninstaller not found' }
    elseif ($uninsResult.TimedOut) { Add-Failure -Failures $failures -Message 'uninstall timed out' }
    elseif ($uninsResult.ExitCode -ne 0) { Add-Failure -Failures $failures -Message ('uninstall exit=' + [string]$uninsResult.ExitCode) }
    if (-not $removed) { Add-Failure -Failures $failures -Message 'installed exe remained after silent uninstall' }
    $configAfterUninstall = ''
    try { $configAfterUninstall = [System.IO.File]::ReadAllText($ConfigPath) } catch { }
    if ($configAfterUninstall -notmatch 'v012_qa_marker') { Add-Failure -Failures $failures -Message 'config.json sentinel not preserved after silent uninstall' }
    Complete-Check -Id 'uninstall.silent_files_removed_userdata_kept' -Failures $failures -PassDetail 'silent uninstall removed binaries and preserved config.json sentinel'

    # 4) Portable ZIP: helper PE, whitelist swap, data/portable.flag untouched, .old cleanup.
    [void](Expand-Archive -LiteralPath $OldZip -DestinationPath $PortableDir -Force)
    [void](Expand-Archive -LiteralPath $NewZip -DestinationPath $NewDir -Force)
    $helperSrc = Join-Path $NewDir 'rookieview-updater.exe'
    $helperDst = Join-Path $PortableDir 'rookieview-updater.exe'
    $failures = New-Object System.Collections.Generic.List[string]
    if (-not (Test-Path -LiteralPath $helperSrc -PathType Leaf)) { Add-Failure -Failures $failures -Message 'rookieview-updater.exe missing from portable zip' }
    else {
        $subsystem = Get-PeSubsystem -Path $helperSrc
        if ($subsystem -ne 2) { Add-Failure -Failures $failures -Message ('helper PE subsystem=' + [string]$subsystem + ' (expected 2 GUI)') }
        if ((Get-BytesContainAscii -Path $helperSrc -Needle 'UPX!') -or (Get-BytesContainAscii -Path $helperSrc -Needle 'UPX0')) { Add-Failure -Failures $failures -Message 'helper contains UPX signature' }
        Copy-Item -LiteralPath $helperSrc -Destination $helperDst -Force
    }
    if (-not (Test-Path -LiteralPath (Join-Path $NewDir 'portable.flag') -PathType Leaf)) { Add-Failure -Failures $failures -Message 'portable.flag missing from portable zip' }
    Complete-Check -Id 'portable.zip_helper_pe_gui_no_upx' -Failures $failures -PassDetail 'portable zip contains rookieview-updater.exe with PE subsystem 2 and no UPX signature'

    $dataDir = Join-Path $PortableDir 'data'
    [void](New-Item -ItemType Directory -Path $dataDir -Force)
    $dataFile = Join-Path $dataDir 'library.db'
    $flagFile = Join-Path $PortableDir 'portable.flag'
    $noteFile = Join-Path $PortableDir 'user-note.txt'
    [System.IO.File]::WriteAllText($dataFile, 'v012-qa-user-data-db', [System.Text.UTF8Encoding]::new($false))
    [System.IO.File]::WriteAllText($flagFile, 'v012-qa-flag-original', [System.Text.UTF8Encoding]::new($false))
    [System.IO.File]::WriteAllText($noteFile, 'v012-qa-user-note', [System.Text.UTF8Encoding]::new($false))
    $dataHashBefore = Get-Sha256Hex $dataFile
    $flagHashBefore = Get-Sha256Hex $flagFile
    $noteHashBefore = Get-Sha256Hex $noteFile
    $oldExeHash = Get-Sha256Hex (Join-Path $PortableDir 'rookieview.exe')
    $newExeHash = Get-Sha256Hex (Join-Path $NewDir 'rookieview.exe')

    $stagedDir = Join-Path $PortableDir '.update\staged'
    [void](New-Item -ItemType Directory -Path $stagedDir -Force)
    $whitelist = @('rookieview.exe','rookieview-cli.exe','rookieview-updater.exe','LICENSE','NOTICE','THIRD_PARTY_NOTICES.md','THIRD_PARTY_LICENSES.txt','ATTRIBUTION.md')
    foreach ($name in $whitelist) {
        $src = Join-Path $NewDir $name
        if (Test-Path -LiteralPath $src -PathType Leaf) { Copy-Item -LiteralPath $src -Destination (Join-Path $stagedDir $name) -Force }
    }
    [System.IO.File]::WriteAllText((Join-Path $stagedDir 'unrelated.txt'), 'keep-unrelated-staged-file', [System.Text.UTF8Encoding]::new($false))
    $deadProc = Start-Process -FilePath 'cmd.exe' -ArgumentList '/c exit 0' -PassThru -WindowStyle Hidden
    [void]$deadProc.WaitForExit(5000)
    $deadPid = $deadProc.Id
    try { $deadProc.Dispose() } catch { }
    $existingIds = @(Get-Process -Name 'rookieview' -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
    $helperArgs = '--parent-pid ' + [string]$deadPid + ' --install-dir "' + $PortableDir + '" --staged-dir "' + $stagedDir + '" --version ' + $NewVersion
    $helperResult = Invoke-ProcessWait -FilePath $helperDst -Arguments $helperArgs -TimeoutMs $TimeoutMs
    $childProc = $null
    try { $childProc = Wait-NewRookieViewProcess -ExePathPrefix $PortableDir -ExistingIds $existingIds -TimeoutMs 15000 } catch { }
    if ($null -ne $childProc) {
        [void]$CleanupPids.Add($childProc.Id)
        $cleanupDeadline = [DateTime]::UtcNow.AddSeconds(8)
        while ([DateTime]::UtcNow -lt $cleanupDeadline) {
            $oldBackupProbe = Test-Path -LiteralPath (Join-Path $PortableDir 'rookieview.exe.old') -PathType Leaf
            $stagedProbe = Test-Path -LiteralPath (Join-Path $stagedDir 'rookieview.exe') -PathType Leaf
            if ((-not $oldBackupProbe) -and (-not $stagedProbe)) { break }
            Start-Sleep -Milliseconds 200
        }
        Start-Sleep -Milliseconds 200
    }
    $failures = New-Object System.Collections.Generic.List[string]
    if ($helperResult.TimedOut) { Add-Failure -Failures $failures -Message 'rookieview-updater timed out' }
    if ($helperResult.ExitCode -ne 0) { Add-Failure -Failures $failures -Message ('rookieview-updater exit=' + [string]$helperResult.ExitCode) }
    $statusPath = Join-Path $PortableDir '.update\update-status.json'
    $statusText = ''
    try { $statusText = [System.IO.File]::ReadAllText($statusPath) } catch { }
    if ($statusText -notmatch '"status"\s*:\s*"applied"' -or $statusText -notmatch [regex]::Escape($NewVersion)) { Add-Failure -Failures $failures -Message ('unexpected update-status.json: ' + $statusText) }
    $swappedHash = Get-Sha256Hex (Join-Path $PortableDir 'rookieview.exe')
    if ($swappedHash -ne $newExeHash) { Add-Failure -Failures $failures -Message ('rookieview.exe not replaced: ' + [string]$swappedHash) }
    if ($oldExeHash -eq $newExeHash) { Add-Failure -Failures $failures -Message 'old/new portable exe hashes unexpectedly identical' }
    if ((Get-Sha256Hex $flagFile) -ne $flagHashBefore) { Add-Failure -Failures $failures -Message 'portable.flag hash changed' }
    if ((Get-Sha256Hex $dataFile) -ne $dataHashBefore) { Add-Failure -Failures $failures -Message 'data/library.db hash changed' }
    if ((Get-Sha256Hex $noteFile) -ne $noteHashBefore) { Add-Failure -Failures $failures -Message 'user-note.txt hash changed' }
    if (-not (Test-Path -LiteralPath (Join-Path $stagedDir 'unrelated.txt') -PathType Leaf)) { Add-Failure -Failures $failures -Message 'unrelated staged file was deleted' }
    $oldBackups = @(Get-ChildItem -LiteralPath $PortableDir -Filter '*.old' -File -ErrorAction SilentlyContinue)
    $stagedExePresent = Test-Path -LiteralPath (Join-Path $stagedDir 'rookieview.exe') -PathType Leaf
    if ($null -eq $childProc) { Add-Failure -Failures $failures -Message 'new rookieview.exe process did not launch from portable dir (cleanup unverified)' }
    if ($oldBackups.Count -ne 0) { Add-Failure -Failures $failures -Message ('leftover .old files: ' + (($oldBackups | ForEach-Object { $_.Name }) -join ',')) }
    if ($stagedExePresent) { Add-Failure -Failures $failures -Message 'staged rookieview.exe not cleaned after --post-update launch' }
    Complete-Check -Id 'portable.whitelist_swap_data_preserved_and_old_cleaned' -Failures $failures -PassDetail ('helper exit=0; exe replaced; portable.flag/data/user-note hashes unchanged; .old and staged whitelist files cleaned after --post-update launch')
    $Evidence['portable'] = [ordered]@{
        helperExitCode = $helperResult.ExitCode
        statusText = $statusText
        oldExeHash = $oldExeHash
        newExeHash = $newExeHash
        swappedHash = $swappedHash
        childPid = $(if ($null -ne $childProc) { $childProc.Id } else { $null })
        dataHashBefore = $dataHashBefore
        flagHashBefore = $flagHashBefore
    }
} catch {
    $FatalError = $_.Exception.Message
    Add-Check -Id 'harness' -Pass $false -Detail ('unexpected error: ' + $FatalError)
} finally {
    foreach ($pidValue in $CleanupPids) {
        try { Stop-Process -Id $pidValue -Force -ErrorAction SilentlyContinue } catch { }
    }
    if ($UninstallerRan) {
        $uninsPath = Join-Path $InstallDir 'unins000.exe'
        if (Test-Path -LiteralPath $uninsPath -PathType Leaf) {
            try { [void](Invoke-ProcessWait -FilePath $uninsPath -Arguments '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -TimeoutMs 30000) } catch { }
        }
    }
    # Restore any existing user config.json; otherwise remove the QA sentinel.
    try {
        if ($ConfigExistedBefore -and $null -ne $ConfigBackup) {
            [System.IO.File]::WriteAllBytes($ConfigPath, $ConfigBackup)
        } elseif (Test-Path -LiteralPath $ConfigPath -PathType Leaf) {
            Remove-Item -LiteralPath $ConfigPath -Force -ErrorAction SilentlyContinue
        }
    } catch { }
    try {
        if (Test-Path -LiteralPath $TempRoot -PathType Container) {
            $fullTempRoot = [System.IO.Path]::GetFullPath($TempRoot)
            $fullSysTemp = [System.IO.Path]::GetFullPath([System.IO.Path]::GetTempPath())
            if ($fullTempRoot.StartsWith($fullSysTemp, [System.StringComparison]::OrdinalIgnoreCase) -and (Split-Path -Leaf $fullTempRoot).StartsWith('RookieView-v012-qa-')) {
                Remove-Item -LiteralPath $TempRoot -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
    } catch { }
}

$OverallPass = ($Checks.Count -gt 0)
foreach ($check in $Checks) { if (-not [bool]$check['pass']) { $OverallPass = $false } }

$report = [ordered]@{
    schema = 'rookieview-v012-updater-and-installer/v1'
    generatedAtUtc = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
    overallPass = $OverallPass
    oldVersion = $OldVersion
    newVersion = $NewVersion
    inputs = [ordered]@{ oldSetup = $OldSetup; newSetup = $NewSetup; oldPortableZip = $OldZip; newPortableZip = $NewZip }
    checks = @($Checks)
    evidence = $Evidence
    fatalError = $FatalError
}

try {
    $outDir = Split-Path -Parent $OutPath
    if (-not (Test-Path -LiteralPath $outDir)) { [void](New-Item -ItemType Directory -Path $outDir -Force) }
    $json = ($report | ConvertTo-Json -Depth 10) + [Environment]::NewLine
    [System.IO.File]::WriteAllText($OutPath, $json, [System.Text.UTF8Encoding]::new($false))
} catch { }

foreach ($check in $Checks) {
    Write-Host (('[' + $(if ($check['pass']) { 'PASS' } else { 'FAIL' }) + '] ') + $check['id'] + ' - ' + $check['detail'])
}
Write-Host ('Overall: ' + $(if ($OverallPass) { 'PASS' } else { 'FAIL' }))
if ($OverallPass) { exit 0 } else { exit 1 }
