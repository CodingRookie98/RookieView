#requires -Version 5.1
<#
.SYNOPSIS
    RookieView S2 local acceptance harness: --version, 24MP first-frame T-03, wheel zoom, cleanup.
.DESCRIPTION
    Repeatable local acceptance checks for the S2 minimal viewing loop. This script never builds
    anything and never edits source files. It launches the supplied release executable, captures
    stderr timing/zoom lines, injects real wheel input at the window center, writes JSON and prints
    a human-readable summary. Exit codes: 0 = PASS (all checks), 1 = FAIL (one or more checks),
    2 = harness error (JSON could not be written).
    ASCII-only source so Windows PowerShell 5.1 and PowerShell 7 parse it identically.
    See scripts/qa/README.md for scope, caveats and JSON structure.
#>
[CmdletBinding()]
param(
    [string]$Exe = 'target/release/rookieview.exe',
    [string]$Sample = 'docs/project/evidence/s0/sample_24mp.jpg',
    [ValidateRange(1, 100)][int]$Runs = 3,
    [string]$OutFile = 'scripts/qa/out/s2-acceptance.json',
    [ValidateRange(1, 600000)][int]$TimeoutMs = 30000,
    [ValidateRange(1, 600000)][int]$ZoomTimeoutMs = 8000,
    [ValidateRange(1, 1000)][int]$PollMs = 10
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$T03MedianLimitMs = 1000.0
$T03WorstLimitMs = 1500.0
$InjectionDelayMs = 100
$ZoomReadyDelayMs = 200
$ZoomSettleMs = 250

. (Join-Path $PSScriptRoot 'common.ps1')

$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)

function Get-CargoWorkspaceVersion {
    param([string]$CargoManifestPath)
    if (-not (Test-Path -LiteralPath $CargoManifestPath -PathType Leaf)) {
        throw ('Cargo workspace manifest not found: ' + $CargoManifestPath)
    }
    $inWorkspacePackage = $false
    $version = $null
    foreach ($rawLine in [System.IO.File]::ReadAllLines($CargoManifestPath)) {
        $line = $rawLine.Trim()
        if ($line -match '^\[([^\]]+)\]\s*(?:#.*)?$') {
            $section = $Matches[1].Trim()
            $inWorkspacePackage = ($section -ceq 'workspace.package')
            continue
        }
        if (-not $inWorkspacePackage) { continue }
        if ($line -match '^version\s*=\s*["'']([^"'']+)["'']\s*(?:#.*)?$') {
            $version = $Matches[1].Trim()
            break
        }
    }
    if ([string]::IsNullOrWhiteSpace($version)) {
        throw ('could not read [workspace.package] version from ' + $CargoManifestPath)
    }
    return $version
}

function Get-ExpectedVersionSubstring {
    param([string]$CargoManifestPath)
    $version = Get-CargoWorkspaceVersion -CargoManifestPath $CargoManifestPath
    return ('RookieView ' + $version)
}

$script:CargoManifestPath = Join-Path $RepoRoot 'Cargo.toml'
$script:ExpectedVersionSubstring = Get-ExpectedVersionSubstring -CargoManifestPath $script:CargoManifestPath

$script:TrackedProcessIds = New-Object System.Collections.ArrayList
$script:FirstFrameRegex = [regex]::new('(?m)^\[rv-timing\]\s+first_frame_with_image\b.*?\bt=([0-9]+(?:\.[0-9]+)?)ms')
$script:TimingLineRegex = [regex]::new('^\[rv-timing\]\s+(\S+)\s*(.*)$')
$script:TimingTRegex = [regex]::new('\bt=([0-9]+(?:\.[0-9]+)?)ms')
$script:DecodeMsRegex = [regex]::new('\bdecode_ms=([0-9]+(?:\.[0-9]+)?)')
$script:SizeRegex = [regex]::new('\bsize=([0-9]+)x([0-9]+)\b')
$script:ZoomRegex = [regex]::new('\[rv-zoom\]\s+zoom=([-+]?[0-9]*\.?[0-9]+(?:[eE][-+]?[0-9]+)?)')
function ConvertTo-InvariantDouble {
    param([string]$Text)
    return [double]::Parse($Text, [System.Globalization.NumberStyles]::Float, [System.Globalization.CultureInfo]::InvariantCulture)
}
function Format-Metric {
    param($Value, [string]$Format = '0.###')
    if ($null -eq $Value) { return '-' }
    return ([double]$Value).ToString($Format, [System.Globalization.CultureInfo]::InvariantCulture)
}
function Get-Statistics {
    param([object[]]$Values)
    $nums = @()
    foreach ($v in @($Values)) { $nums += [double]$v }
    $count = $nums.Count
    if ($count -eq 0) {
        return [pscustomobject]@{ count = 0; medianMs = $null; minMs = $null; worstMs = $null }
    }
    $sorted = @($nums | Sort-Object)
    $mid = [int][math]::Floor($sorted.Count / 2)
    if (($sorted.Count % 2) -eq 1) {
        $median = [double]$sorted[$mid]
    } else {
        $median = ([double]$sorted[$mid - 1] + [double]$sorted[$mid]) / 2.0
    }
    return [pscustomobject]@{
        count    = $sorted.Count
        medianMs = [math]::Round($median, 3)
        minMs    = [math]::Round([double]$sorted[0], 3)
        worstMs  = [math]::Round([double]$sorted[$sorted.Count - 1], 3)
    }
}
function Start-RookieViewProcess {
    param(
        [string]$ExePath,
        [string]$SamplePath,
        [string]$StdOutPath,
        [string]$StdErrPath,
        [bool]$EnableTiming = $true
    )
    $previous = [System.Environment]::GetEnvironmentVariable('RV_TIMING', 'Process')
    try {
        if ($EnableTiming) {
            [System.Environment]::SetEnvironmentVariable('RV_TIMING', '1', 'Process')
        }
        $arguments = '--profile=classic "' + $SamplePath + '"'
        $proc = Start-Process -FilePath $ExePath -ArgumentList $arguments -PassThru -RedirectStandardOutput $StdOutPath -RedirectStandardError $StdErrPath -ErrorAction Stop
        [void]$proc.Handle  # PS 5.1: cache handle before exit so ExitCode is populated
        Add-TrackedProcessId -ProcessId $proc.Id
        return $proc
    } finally {
        [System.Environment]::SetEnvironmentVariable('RV_TIMING', $previous, 'Process')
    }
}
function ConvertTo-TimingEvents {
    param([string]$Text)
    $events = @()
    foreach ($line in @(ConvertTo-NonEmptyLines -Text $Text)) {
        $m = $script:TimingLineRegex.Match($line)
        if (-not $m.Success) { continue }
        $label = $m.Groups[1].Value
        $rest = $m.Groups[2].Value
        $ev = [ordered]@{
            label = $label
            tMs   = $null
            raw   = $line
        }
        $tm = $script:TimingTRegex.Match($rest)
        if ($tm.Success) {
            $ev['tMs'] = [math]::Round((ConvertTo-InvariantDouble -Text $tm.Groups[1].Value), 3)
        }
        if ($label -eq 'image_decoded') {
            $dm = $script:DecodeMsRegex.Match($rest)
            if ($dm.Success) {
                $ev['decodeMs'] = [math]::Round((ConvertTo-InvariantDouble -Text $dm.Groups[1].Value), 3)
            }
            $sm = $script:SizeRegex.Match($rest)
            if ($sm.Success) {
                $ev['width'] = [int]$sm.Groups[1].Value
                $ev['height'] = [int]$sm.Groups[2].Value
            }
        }
        $events += $ev
    }
    return $events
}
function Get-TimingEventValue {
    param([object[]]$Events, [string]$Label, [string]$Field)
    foreach ($ev in @($Events)) {
        if ($null -eq $ev) { continue }
        if ([string]$ev['label'] -eq $Label -and $ev.Contains($Field)) {
            return $ev[$Field]
        }
    }
    return $null
}
function Get-ZoomValues {
    param([string]$Text)
    $values = @()
    if ([string]::IsNullOrEmpty($Text)) { return @() }
    foreach ($line in ($Text -split "\r?\n")) {
        if ($line -eq '') { continue }
        $m = $script:ZoomRegex.Match($line)
        if ($m.Success) {
            $parsed = 0.0
            if ([double]::TryParse($m.Groups[1].Value, [System.Globalization.NumberStyles]::Float, [System.Globalization.CultureInfo]::InvariantCulture, [ref]$parsed)) {
                $values += $parsed
            }
        }
    }
    return $values
}
function Get-DistinctDoubles {
    param([object[]]$Values)
    $seen = @{}
    $distinct = @()
    foreach ($val in @($Values)) {
        $d = [double]$val
        $key = $d.ToString('R', [System.Globalization.CultureInfo]::InvariantCulture)
        if (-not $seen.ContainsKey($key)) {
            $seen[$key] = $true
            $distinct += $d
        }
    }
    return $distinct
}
function Invoke-VersionCheck {
    param([string]$ExePath, [string]$TempDir, [int]$TimeoutMs)
    $result = [ordered]@{
        status = 'fail'; reason = $null; exitCode = $null
        stdout = ''; stderr = ''; durationMs = $null
        expectedSubstring = $script:ExpectedVersionSubstring
    }
    if (-not (Test-Path -LiteralPath $ExePath -PathType Leaf)) {
        $result['reason'] = 'executable not found: ' + $ExePath
        return $result
    }
    $stdoutPath = Join-Path $TempDir 'version.stdout.txt'
    $stderrPath = Join-Path $TempDir 'version.stderr.txt'
    $proc = $null
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        $proc = Start-Process -FilePath $ExePath -ArgumentList '--version' -PassThru -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath -ErrorAction Stop
        [void]$proc.Handle  # PS 5.1: cache handle before exit so ExitCode is populated
        Add-TrackedProcessId -ProcessId $proc.Id
        $exited = $proc.WaitForExit($TimeoutMs)
        if (-not $exited) {
            [void](Stop-HarnessProcess -Process $proc)
            $result['reason'] = ('timed out after {0}ms waiting for --version to exit' -f $TimeoutMs)
        } else {
            $result['exitCode'] = $proc.ExitCode
        }
        $result['stdout'] = Read-SharedText -Path $stdoutPath
        $result['stderr'] = Read-SharedText -Path $stderrPath
        if ($exited) {
            if ($result['exitCode'] -ne 0) {
                $result['reason'] = ('--version exited with code {0}' -f [string]$result['exitCode'])
            } elseif ($result['stdout'].IndexOf($script:ExpectedVersionSubstring, [System.StringComparison]::Ordinal) -lt 0) {
                $result['reason'] = '--version stdout does not contain ' + $script:ExpectedVersionSubstring
            } else {
                $result['status'] = 'pass'
                $result['reason'] = $null
            }
        }
    } catch {
        $result['reason'] = 'version check error: ' + $_.Exception.Message
    } finally {
        if ($null -ne $proc) {
            [void](Stop-HarnessProcess -Process $proc)
            try { $proc.Dispose() } catch { }
        }
        $sw.Stop()
    }
    $result['durationMs'] = [math]::Round($sw.Elapsed.TotalMilliseconds, 3)
    return $result
}
function Invoke-FirstFrameRun {
    param([int]$Index, [string]$ExePath, [string]$SamplePath, [string]$TempDir, [int]$TimeoutMs, [int]$PollMs)
    $result = [ordered]@{
        index = $Index; status = 'fail'; reason = $null
        firstFrameMs = $null; windowCreatedMs = $null; imageDecodedMs = $null
        decodeMs = $null; decodedWidth = $null; decodedHeight = $null
        imageBytesReadMs = $null; mainEntryMs = $null; observedAtMs = $null
        timedOut = $false; exitedBeforeFirstFrame = $false; exitCode = $null
        processAliveWhenObserved = $null; terminatedByHarness = $false
        timingEvents = @(); rawStderr = @(); rawStdout = @()
    }
    $stdoutPath = Join-Path $TempDir ('run{0}.stdout.txt' -f $Index)
    $stderrPath = Join-Path $TempDir ('run{0}.stderr.txt' -f $Index)
    $proc = $null
    $stderrText = ''
    $stdoutText = ''
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        $proc = Start-RookieViewProcess -ExePath $ExePath -SamplePath $SamplePath -StdOutPath $stdoutPath -StdErrPath $stderrPath -EnableTiming $true
        while ($true) {
            $stderrText = Read-SharedText -Path $stderrPath
            $m = $script:FirstFrameRegex.Match($stderrText)
            if ($m.Success) {
                $result['firstFrameMs'] = [math]::Round((ConvertTo-InvariantDouble -Text $m.Groups[1].Value), 3)
                $result['processAliveWhenObserved'] = Test-ProcessAlive -Process $proc
                break
            }
            if (-not (Test-ProcessAlive -Process $proc)) {
                $result['exitedBeforeFirstFrame'] = $true
                $result['exitCode'] = Get-ProcessExitCodeSafe -Process $proc
                break
            }
            if ($sw.ElapsedMilliseconds -ge $TimeoutMs) {
                $result['timedOut'] = $true
                break
            }
            Start-Sleep -Milliseconds $PollMs
        }
        $result['observedAtMs'] = [math]::Round($sw.Elapsed.TotalMilliseconds, 3)
        if ($null -ne $result['firstFrameMs']) {
            Start-Sleep -Milliseconds 25
        }
    } catch {
        if ([string]::IsNullOrEmpty([string]$result['reason'])) {
            $result['reason'] = 'first-frame run error: ' + $_.Exception.Message
        }
    } finally {
        if ($null -ne $proc) {
            $aliveBeforeStop = Test-ProcessAlive -Process $proc
            [void](Stop-HarnessProcess -Process $proc)
            $result['terminatedByHarness'] = $aliveBeforeStop
            try { $proc.Dispose() } catch { }
        }
        $sw.Stop()
    }
    $stderrText = Read-SharedText -Path $stderrPath
    $stdoutText = Read-SharedText -Path $stdoutPath
    $events = @(ConvertTo-TimingEvents -Text $stderrText)
    $result['timingEvents'] = @($events)
    $result['rawStderr'] = @(ConvertTo-NonEmptyLines -Text $stderrText)
    $result['rawStdout'] = @(ConvertTo-NonEmptyLines -Text $stdoutText)
    $result['windowCreatedMs'] = Get-TimingEventValue -Events $events -Label 'window_created' -Field 'tMs'
    $result['imageDecodedMs'] = Get-TimingEventValue -Events $events -Label 'image_decoded' -Field 'tMs'
    $result['decodeMs'] = Get-TimingEventValue -Events $events -Label 'image_decoded' -Field 'decodeMs'
    $result['decodedWidth'] = Get-TimingEventValue -Events $events -Label 'image_decoded' -Field 'width'
    $result['decodedHeight'] = Get-TimingEventValue -Events $events -Label 'image_decoded' -Field 'height'
    $result['imageBytesReadMs'] = Get-TimingEventValue -Events $events -Label 'image_bytes_read' -Field 'tMs'
    $result['mainEntryMs'] = Get-TimingEventValue -Events $events -Label 'main_entry' -Field 'tMs'
    if ($null -ne $result['firstFrameMs'] -and [string]::IsNullOrEmpty([string]$result['reason'])) {
        $result['status'] = 'pass'
        $result['reason'] = $null
    } elseif (-not [string]::IsNullOrEmpty([string]$result['reason'])) {
        # keep the captured error reason
    } elseif ($result['exitedBeforeFirstFrame']) {
        $result['reason'] = ('process exited before first_frame_with_image (exit code {0})' -f [string]$result['exitCode'])
    } elseif ($result['timedOut']) {
        $result['reason'] = ('timed out after {0}ms waiting for first_frame_with_image' -f $TimeoutMs)
    } else {
        $result['reason'] = 'first_frame_with_image was not observed'
    }
    return $result
}
function New-FirstFrameErrorResult {
    param([string]$Reason, [int]$RunsRequested)
    return [ordered]@{
        status = 'fail'; reason = $Reason
        thresholds = [ordered]@{ medianMs = $T03MedianLimitMs; worstMs = $T03WorstLimitMs }
        runsRequested = $RunsRequested; runsCompleted = 0
        medianMs = $null; worstMs = $null; minMs = $null
        medianPass = $false; worstPass = $false; runs = @()
    }
}
function Invoke-FirstFrameCheck {
    param([string]$ExePath, [string]$SamplePath, [string]$TempDir, [int]$Runs, [int]$TimeoutMs, [int]$PollMs)
    $check = [ordered]@{
        status = 'fail'; reason = $null
        thresholds = [ordered]@{ medianMs = $T03MedianLimitMs; worstMs = $T03WorstLimitMs }
        runsRequested = $Runs; runsCompleted = 0
        medianMs = $null; worstMs = $null; minMs = $null
        medianPass = $false; worstPass = $false; runs = @()
    }
    if (-not (Test-Path -LiteralPath $ExePath -PathType Leaf)) {
        $check['reason'] = 'executable not found: ' + $ExePath
        return $check
    }
    if (-not (Test-Path -LiteralPath $SamplePath -PathType Leaf)) {
        $check['reason'] = 'sample image not found: ' + $SamplePath
        return $check
    }
    $runResults = @()
    for ($i = 1; $i -le $Runs; $i++) {
        $run = $null
        try {
            $run = Invoke-FirstFrameRun -Index $i -ExePath $ExePath -SamplePath $SamplePath -TempDir $TempDir -TimeoutMs $TimeoutMs -PollMs $PollMs
        } catch {
            $run = [ordered]@{
                index = $i; status = 'fail'; reason = ('run error: ' + $_.Exception.Message)
                firstFrameMs = $null; windowCreatedMs = $null; imageDecodedMs = $null; decodeMs = $null
                decodedWidth = $null; decodedHeight = $null; imageBytesReadMs = $null; mainEntryMs = $null
                observedAtMs = $null; timedOut = $false; exitedBeforeFirstFrame = $false; exitCode = $null
                processAliveWhenObserved = $null; terminatedByHarness = $false
                timingEvents = @(); rawStderr = @(); rawStdout = @()
            }
        }
        $runResults += $run
    }
    $values = @()
    $failures = @()
    foreach ($r in $runResults) {
        if ($null -ne $r['firstFrameMs']) {
            $values += [double]$r['firstFrameMs']
        } else {
            $failures += ('run {0}: {1}' -f [string]$r['index'], [string]$r['reason'])
        }
    }
    $stats = Get-Statistics -Values $values
    $check['runs'] = @($runResults)
    $check['runsCompleted'] = [int]$stats.count
    $check['medianMs'] = $stats.medianMs
    $check['worstMs'] = $stats.worstMs
    $check['minMs'] = $stats.minMs
    if ($stats.count -gt 0) {
        $check['medianPass'] = ([double]$stats.medianMs -le $T03MedianLimitMs)
        $check['worstPass'] = ([double]$stats.worstMs -le $T03WorstLimitMs)
    }
    $reasons = @()
    if ($failures.Count -gt 0) { $reasons += ($failures -join '; ') }
    if ($stats.count -lt $Runs) {
        $reasons += ('only {0}/{1} runs produced first_frame_with_image' -f $stats.count, $Runs)
    }
    if ($stats.count -gt 0) {
        if (-not $check['medianPass']) {
            $reasons += ('median {0}ms > {1}ms' -f (Format-Metric $stats.medianMs), (Format-Metric $T03MedianLimitMs))
        }
        if (-not $check['worstPass']) {
            $reasons += ('worst {0}ms > {1}ms' -f (Format-Metric $stats.worstMs), (Format-Metric $T03WorstLimitMs))
        }
    }
    if ($reasons.Count -eq 0) {
        $check['status'] = 'pass'
        $check['reason'] = $null
    } else {
        $check['status'] = 'fail'
        $check['reason'] = $reasons -join '; '
    }
    return $check
}
function New-ZoomResult {
    return [ordered]@{
        status = 'fail'; reason = $null; firstFrameMs = $null
        windowHandle = $null; windowRect = $null; clientRect = $null; centerScreen = $null
        foregroundBeforeInjection = $null; foregroundAfterInjection = $null
        windowWasForeground = $false; refocusAttempts = 0; injectionsWhileForeground = 0
        injectedPlus = 0; injectedMinus = 0; cursorSetAllSucceeded = $true
        processAliveAfterInjection = $false; processAliveAtEnd = $false
        exitCode = $null; timedOutWaitingReady = $false; exitedBeforeReady = $false
        terminatedByHarness = $false; zoomLineCount = 0
        zoomValues = @(); distinctZoomValues = @(); rawStderr = @(); rawStdout = @()
    }
}
function Invoke-ZoomCheck {
    param([string]$ExePath, [string]$SamplePath, [string]$TempDir, [int]$TimeoutMs, [int]$ZoomTimeoutMs, [int]$PollMs)
    $result = New-ZoomResult
    if (-not (Test-Path -LiteralPath $ExePath -PathType Leaf)) {
        $result['reason'] = 'executable not found: ' + $ExePath
        return $result
    }
    if (-not (Test-Path -LiteralPath $SamplePath -PathType Leaf)) {
        $result['reason'] = 'sample image not found: ' + $SamplePath
        return $result
    }
    $stdoutPath = Join-Path $TempDir 'zoom.stdout.txt'
    $stderrPath = Join-Path $TempDir 'zoom.stderr.txt'
    $proc = $null
    $stderrText = ''
    $stdoutText = ''
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $handle = [IntPtr]::Zero
    $firstFrameSeen = $false
    try {
        $proc = Start-RookieViewProcess -ExePath $ExePath -SamplePath $SamplePath -StdOutPath $stdoutPath -StdErrPath $stderrPath -EnableTiming $true
        while ($true) {
            $stderrText = Read-SharedText -Path $stderrPath
            if (-not $firstFrameSeen) {
                $fm = $script:FirstFrameRegex.Match($stderrText)
                if ($fm.Success) {
                    $firstFrameSeen = $true
                    $result['firstFrameMs'] = [math]::Round((ConvertTo-InvariantDouble -Text $fm.Groups[1].Value), 3)
                }
            }
            if (-not (Test-ProcessAlive -Process $proc)) {
                $result['exitedBeforeReady'] = $true
                $result['exitCode'] = Get-ProcessExitCodeSafe -Process $proc
                break
            }
            $handle = [IntPtr]::Zero
            try { $proc.Refresh(); $handle = $proc.MainWindowHandle } catch { $handle = [IntPtr]::Zero }
            if ($firstFrameSeen -and $handle -ne [IntPtr]::Zero) { break }
            if ($sw.ElapsedMilliseconds -ge $TimeoutMs) {
                $result['timedOutWaitingReady'] = $true
                break
            }
            Start-Sleep -Milliseconds $PollMs
        }
        if ($firstFrameSeen -and (-not $result['exitedBeforeReady']) -and (-not $result['timedOutWaitingReady']) -and $handle -ne [IntPtr]::Zero) {
            $hWnd = $handle
            $result['windowHandle'] = $hWnd.ToInt64()
            $windowRect = New-Object RvQa.RECT
            $windowRectOk = [RvQa.NativeMethods]::GetWindowRect($hWnd, [ref]$windowRect)
            if ($windowRectOk) {
                $result['windowRect'] = [ordered]@{
                    left = $windowRect.Left; top = $windowRect.Top
                    right = $windowRect.Right; bottom = $windowRect.Bottom
                    width = ($windowRect.Right - $windowRect.Left)
                    height = ($windowRect.Bottom - $windowRect.Top)
                }
            }
            $clientRect = New-Object RvQa.RECT
            $clientRectOk = [RvQa.NativeMethods]::GetClientRect($hWnd, [ref]$clientRect)
            if ($clientRectOk) {
                $result['clientRect'] = [ordered]@{
                    left = $clientRect.Left; top = $clientRect.Top
                    right = $clientRect.Right; bottom = $clientRect.Bottom
                    width = ($clientRect.Right - $clientRect.Left)
                    height = ($clientRect.Bottom - $clientRect.Top)
                }
            }
            $clientWidth = $clientRect.Right - $clientRect.Left
            $clientHeight = $clientRect.Bottom - $clientRect.Top
            if (-not $clientRectOk) {
                $result['reason'] = ('GetClientRect failed for window handle {0}' -f [string]$result['windowHandle'])
            } elseif ($clientWidth -le 0 -or $clientHeight -le 0) {
                $result['reason'] = ('window client area is empty ({0}x{1})' -f $clientWidth, $clientHeight)
            } else {
                $centerPoint = New-Object RvQa.POINT
                $centerPoint.X = [int](($clientRect.Left + $clientRect.Right) / 2)
                $centerPoint.Y = [int](($clientRect.Top + $clientRect.Bottom) / 2)
                $clientToScreenOk = [RvQa.NativeMethods]::ClientToScreen($hWnd, [ref]$centerPoint)
                if (-not $clientToScreenOk) {
                    $result['reason'] = 'ClientToScreen failed for the window client center'
                } else {
                    $result['centerScreen'] = [ordered]@{ x = $centerPoint.X; y = $centerPoint.Y }
                    $fgBefore = [RvQa.NativeMethods]::GetForegroundWindow()
                    $result['foregroundBeforeInjection'] = $fgBefore.ToInt64()
                    Start-Sleep -Milliseconds $ZoomReadyDelayMs
                    $wheelFlag = [RvQa.NativeMethods]::MOUSEEVENTF_WHEEL
                    $wheelDeltas = @(120, 120, 120, 120, -120, -120, -120, -120, -120, -120, -120, -120)
                    foreach ($delta in $wheelDeltas) {
                        if (-not (Test-ProcessAlive -Process $proc)) { break }
                        $fgNow = [RvQa.NativeMethods]::GetForegroundWindow()
                        if ($fgNow -ne $hWnd) {
                            $result['refocusAttempts'] = [int]$result['refocusAttempts'] + 1
                            [void][RvQa.NativeMethods]::ForceForeground($hWnd)
                            $fgNow = [RvQa.NativeMethods]::GetForegroundWindow()
                        }
                        if (-not [RvQa.NativeMethods]::SetCursorPos($centerPoint.X, $centerPoint.Y)) {
                            $result['cursorSetAllSucceeded'] = $false
                        }
                        if ($fgNow -eq $hWnd) {
                            $result['injectionsWhileForeground'] = [int]$result['injectionsWhileForeground'] + 1
                        }
                        [RvQa.NativeMethods]::mouse_event($wheelFlag, 0, 0, $delta, [UIntPtr]::Zero)
                        if ($delta -gt 0) {
                            $result['injectedPlus'] = [int]$result['injectedPlus'] + 1
                        } else {
                            $result['injectedMinus'] = [int]$result['injectedMinus'] + 1
                        }
                        Start-Sleep -Milliseconds $InjectionDelayMs
                    }
                    $fgAfter = [RvQa.NativeMethods]::GetForegroundWindow()
                    $result['foregroundAfterInjection'] = $fgAfter.ToInt64()
                    $result['windowWasForeground'] = ([int]$result['injectionsWhileForeground'] -eq 12)
                    $result['processAliveAfterInjection'] = Test-ProcessAlive -Process $proc
                    $zoomWait = [System.Diagnostics.Stopwatch]::StartNew()
                    while ($true) {
                        $stderrText = Read-SharedText -Path $stderrPath
                        $valsNow = @(Get-ZoomValues -Text $stderrText)
                        $distinctNow = @(Get-DistinctDoubles -Values $valsNow)
                        if ($distinctNow.Count -ge 2) { break }
                        if (-not (Test-ProcessAlive -Process $proc)) { break }
                        if ($zoomWait.ElapsedMilliseconds -ge $ZoomTimeoutMs) { break }
                        Start-Sleep -Milliseconds $PollMs
                    }
                    $zoomWait.Stop()
                    Start-Sleep -Milliseconds $ZoomSettleMs
                    $stderrText = Read-SharedText -Path $stderrPath
                    $result['processAliveAtEnd'] = Test-ProcessAlive -Process $proc
                }
            }
        }
    } catch {
        if ([string]::IsNullOrEmpty([string]$result['reason'])) {
            $result['reason'] = 'zoom check error: ' + $_.Exception.Message
        }
    } finally {
        if ($null -ne $proc) {
            $aliveBeforeStop = Test-ProcessAlive -Process $proc
            if (-not $aliveBeforeStop) {
                $exit = Get-ProcessExitCodeSafe -Process $proc
                if ($null -ne $exit) { $result['exitCode'] = $exit }
            }
            [void](Stop-HarnessProcess -Process $proc)
            $result['terminatedByHarness'] = $aliveBeforeStop
            try { $proc.Dispose() } catch { }
        }
        $sw.Stop()
    }
    $stderrText = Read-SharedText -Path $stderrPath
    $stdoutText = Read-SharedText -Path $stdoutPath
    $zoomValues = @(Get-ZoomValues -Text $stderrText)
    $distinctZoomValues = @(Get-DistinctDoubles -Values $zoomValues)
    $result['zoomValues'] = @($zoomValues)
    $result['distinctZoomValues'] = @($distinctZoomValues)
    $result['zoomLineCount'] = [int]$zoomValues.Count
    $result['rawStderr'] = @(ConvertTo-NonEmptyLines -Text $stderrText)
    $result['rawStdout'] = @(ConvertTo-NonEmptyLines -Text $stdoutText)
    if ([string]::IsNullOrWhiteSpace([string]$result['reason'])) {
        if ($result['exitedBeforeReady']) {
            $result['reason'] = ('process exited before first_frame_with_image/window was ready (exit code {0})' -f [string]$result['exitCode'])
        } elseif ($result['timedOutWaitingReady']) {
            $result['reason'] = ('timed out after {0}ms waiting for first_frame_with_image and a non-zero window handle' -f $TimeoutMs)
        } elseif (-not $firstFrameSeen) {
            $result['reason'] = 'first_frame_with_image was not observed'
        } elseif ($handle -eq [IntPtr]::Zero) {
            $result['reason'] = 'main window handle was zero'
        } elseif (-not $result['processAliveAfterInjection']) {
            $result['reason'] = ('process exited during or after wheel injection (exit code {0})' -f [string]$result['exitCode'])
        } elseif ([int]$result['injectedPlus'] -lt 4 -or [int]$result['injectedMinus'] -lt 8) {
            $result['reason'] = ('wheel injection incomplete: plus={0}/4 minus={1}/8' -f [string]$result['injectedPlus'], [string]$result['injectedMinus'])
        } elseif ($distinctZoomValues.Count -lt 2) {
            $result['reason'] = ('expected at least 2 distinct [rv-zoom] values after wheel injection; got {0} distinct value(s) from {1} zoom line(s); injectionsWhileForeground={2}/12' -f $distinctZoomValues.Count, $zoomValues.Count, [string]$result['injectionsWhileForeground'])
        } elseif (-not $result['processAliveAtEnd']) {
            $result['reason'] = ('process exited after wheel injection (exit code {0})' -f [string]$result['exitCode'])
        } else {
            $result['status'] = 'pass'
            $result['reason'] = $null
        }
    }
    return $result
}
function Invoke-CleanupCheck {
    param([int[]]$PreexistingIds)
    foreach ($trackedPid in @($script:TrackedProcessIds)) {
        $p = $null
        try { $p = Get-Process -Id $trackedPid -ErrorAction SilentlyContinue } catch { $p = $null }
        if ($null -ne $p) {
            [void](Stop-HarnessProcess -Process $p)
            try { $p.Dispose() } catch { }
        }
    }
    $residual = @(Get-RookieviewProcesses)
    $residualIds = @($residual | ForEach-Object { $_.Id })
    $trackedAlive = @()
    foreach ($trackedPid in @($script:TrackedProcessIds)) {
        if ($residualIds -contains $trackedPid) {
            $trackedAlive += $trackedPid
        } else {
            $p = $null
            try { $p = Get-Process -Id $trackedPid -ErrorAction SilentlyContinue } catch { $p = $null }
            if ($null -ne $p) { $trackedAlive += $trackedPid }
        }
    }
    $result = [ordered]@{
        status = 'pass'
        reason = $null
        trackedProcessIds = @($script:TrackedProcessIds)
        preexistingRookieviewProcessIds = @($PreexistingIds)
        residualRookieviewProcessIds = @($residualIds)
        residualTrackedProcessIds = @($trackedAlive)
    }
    if ($residualIds.Count -gt 0 -or $trackedAlive.Count -gt 0) {
        $result['status'] = 'fail'
        $parts = @()
        if ($trackedAlive.Count -gt 0) {
            $parts += ('harness-started pid(s) still running: ' + ($trackedAlive -join ','))
        }
        $other = @($residualIds | Where-Object { $trackedAlive -notcontains $_ })
        if ($other.Count -gt 0) {
            $parts += ('other rookieview pid(s) still running: ' + ($other -join ','))
        }
        $result['reason'] = $parts -join '; '
    }
    return $result
}

# --- user32 input-injection / window geometry interop ---
Initialize-QaNativeMethods

# --- resolve inputs and output ---
$ExePath = Resolve-RepoPath -Path $Exe -BaseDir $RepoRoot
$SamplePath = Resolve-RepoPath -Path $Sample -BaseDir $RepoRoot
$OutPath = Resolve-RepoPath -Path $OutFile -BaseDir $RepoRoot
$exeExists = Test-Path -LiteralPath $ExePath -PathType Leaf
$sampleExists = Test-Path -LiteralPath $SamplePath -PathType Leaf

$hostInfo = Get-QaHostInfo

$preexistingProcesses = @(Get-RookieviewProcesses)
$preexistingIds = @($preexistingProcesses | ForEach-Object { $_.Id })

$tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ('rookieview-s2-qa-' + [Guid]::NewGuid().ToString('N'))
[void](New-Item -ItemType Directory -Path $tempDir -Force)

$jsonWriteError = $false
$overallPass = $false
$overallStatus = 'fail'
$checksPassed = 0
try {
    try {
        $versionResult = Invoke-VersionCheck -ExePath $ExePath -TempDir $tempDir -TimeoutMs $TimeoutMs
    } catch {
        $versionResult = [ordered]@{
            status = 'fail'; reason = ('version check error: ' + $_.Exception.Message)
            exitCode = $null; stdout = ''; stderr = ''; durationMs = $null
            expectedSubstring = $script:ExpectedVersionSubstring
        }
    }
    try {
        $firstFrameResult = Invoke-FirstFrameCheck -ExePath $ExePath -SamplePath $SamplePath -TempDir $tempDir -Runs $Runs -TimeoutMs $TimeoutMs -PollMs $PollMs
    } catch {
        $firstFrameResult = New-FirstFrameErrorResult -Reason ('first-frame check error: ' + $_.Exception.Message) -RunsRequested $Runs
    }
    try {
        $zoomResult = Invoke-ZoomCheck -ExePath $ExePath -SamplePath $SamplePath -TempDir $tempDir -TimeoutMs $TimeoutMs -ZoomTimeoutMs $ZoomTimeoutMs -PollMs $PollMs
    } catch {
        $zoomResult = New-ZoomResult
        $zoomResult['reason'] = 'zoom check error: ' + $_.Exception.Message
    }
    $cleanupResult = Invoke-CleanupCheck -PreexistingIds $preexistingIds

    $statuses = @($versionResult['status'], $firstFrameResult['status'], $zoomResult['status'], $cleanupResult['status'])
    $checksPassed = @($statuses | Where-Object { $_ -eq 'pass' }).Count
    $overallPass = ($checksPassed -eq 4)
    if ($overallPass) { $overallStatus = 'pass' }
    $overallExit = 1
    if ($overallPass) { $overallExit = 0 }

    $parameters = [ordered]@{
        exe           = $ExePath
        exeExists     = $exeExists
        exeBytes      = $null
        sample        = $SamplePath
        sampleExists  = $sampleExists
        sampleBytes   = $null
        runs          = $Runs
        timeoutMs     = $TimeoutMs
        zoomTimeoutMs = $ZoomTimeoutMs
        pollMs        = $PollMs
        outFile       = $OutPath
        thresholds    = [ordered]@{
            t03MedianMs = $T03MedianLimitMs
            t03WorstMs  = $T03WorstLimitMs
            zoomMinDistinctValues = 2
        }
        wheelInjection = [ordered]@{
            plusCount = 4; plusDelta = 120
            minusCount = 8; minusDelta = -120
            delayMs = $InjectionDelayMs
            zoomReadyDelayMs = $ZoomReadyDelayMs
            zoomSettleMs = $ZoomSettleMs
        }
    }
    if ($exeExists) {
        try { $parameters['exeBytes'] = [int64](Get-Item -LiteralPath $ExePath).Length } catch { }
    }
    if ($sampleExists) {
        try { $parameters['sampleBytes'] = [int64](Get-Item -LiteralPath $SamplePath).Length } catch { }
    }

    $result = [ordered]@{
        schema = 'rookieview-s2-acceptance/v1'
        generatedAtUtc = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
        host = $hostInfo
        parameters = $parameters
        overall = [ordered]@{
            status = $overallStatus
            exitCode = $overallExit
            checksTotal = 4
            checksPassed = $checksPassed
        }
        checks = [ordered]@{
            version = $versionResult
            firstFrame = $firstFrameResult
            zoom = $zoomResult
            cleanup = $cleanupResult
        }
        notes = @(
            'T-03 first_frame_with_image t is measured inside the app from main() entry to the next-frame callback after the image frame; OS loader time is excluded.',
            'Each first-frame run is a fresh process with RV_TIMING=1; full stdout/stderr are captured and the process is terminated after the timing line is observed.',
            'The zoom check launches a separate process, moves the cursor to the client-area center and injects mouse_event wheel +120 x4 then -120 x8.',
            'Zoom passes on at least two distinct [rv-zoom] values and process liveness only; exact zoom values, step size and limits are intentionally not asserted.',
            'Cleanup passes only when no rookieview-named process remains and no harness-tracked PID remains; pre-existing rookieview processes are never killed by this harness and make cleanup fail.'
        )
    }

    try {
        $outDir = Split-Path -Parent $OutPath
        if (-not (Test-Path -LiteralPath $outDir)) {
            [void](New-Item -ItemType Directory -Path $outDir -Force)
        }
        $json = $result | ConvertTo-Json -Depth 16
        $utf8NoBom = [System.Text.UTF8Encoding]::new($false)
        [System.IO.File]::WriteAllText($OutPath, $json + [Environment]::NewLine, $utf8NoBom)
    } catch {
        $jsonWriteError = $true
        Write-Output ('ERROR: failed to write JSON: ' + $_.Exception.Message)
    }

    Write-Output ''
    Write-Output '=== RookieView S2 acceptance ==='
    Write-Output ('exe      : {0} (exists={1})' -f $ExePath, [string]$exeExists)
    Write-Output ('sample   : {0} (exists={1})' -f $SamplePath, [string]$sampleExists)
    Write-Output ('settings : runs={0}, timeout={1}ms, zoomTimeout={2}ms, poll={3}ms' -f $Runs, $TimeoutMs, $ZoomTimeoutMs, $PollMs)

    $verStatus = ([string]$versionResult['status']).ToUpperInvariant()
    Write-Output ('[version] {0} - exit={1}, stdout="{2}"' -f $verStatus, [string]$versionResult['exitCode'], (([string]$versionResult['stdout']).Trim()))
    if ($versionResult['status'] -ne 'pass') {
        Write-Output ('  reason: ' + [string]$versionResult['reason'])
    }

    $ffStatus = ([string]$firstFrameResult['status']).ToUpperInvariant()
    Write-Output ('[first-frame T-03] {0} - runs={1}/{2}, median={3}ms, worst={4}ms (limits: median<=1000ms, worst<=1500ms)' -f $ffStatus, [string]$firstFrameResult['runsCompleted'], [string]$firstFrameResult['runsRequested'], (Format-Metric $firstFrameResult['medianMs']), (Format-Metric $firstFrameResult['worstMs']))
    foreach ($r in @($firstFrameResult['runs'])) {
        $runStatus = ([string]$r['status']).ToUpperInvariant()
        $sizeText = (Format-Metric $r['decodedWidth'] '0') + 'x' + (Format-Metric $r['decodedHeight'] '0')
        Write-Output ('  run {0}: {1} first_frame={2}ms window_created={3}ms image_decoded={4}ms decode_ms={5} size={6}' -f [string]$r['index'], $runStatus, (Format-Metric $r['firstFrameMs']), (Format-Metric $r['windowCreatedMs']), (Format-Metric $r['imageDecodedMs']), (Format-Metric $r['decodeMs']), $sizeText)
        if ($r['status'] -ne 'pass') {
            Write-Output ('    reason: ' + [string]$r['reason'])
        }
    }
    if ($firstFrameResult['status'] -ne 'pass') {
        Write-Output ('  reason: ' + [string]$firstFrameResult['reason'])
    }

    $zoomStatus = ([string]$zoomResult['status']).ToUpperInvariant()
    $zoomValuesText = '-'
    $zoomValueArray = @($zoomResult['zoomValues'])
    if ($zoomValueArray.Count -gt 0) {
        $formatted = @()
        foreach ($zv in $zoomValueArray) { $formatted += (Format-Metric $zv) }
        $zoomValuesText = $formatted -join ', '
    }
    $distinctCount = @($zoomResult['distinctZoomValues']).Count
    Write-Output ('[zoom] {0} - values=[{1}], distinct={2}, injected=+{3}/-{4}, aliveAfterInjection={5}, aliveAtEnd={6}' -f $zoomStatus, $zoomValuesText, $distinctCount, [string]$zoomResult['injectedPlus'], [string]$zoomResult['injectedMinus'], [string]$zoomResult['processAliveAfterInjection'], [string]$zoomResult['processAliveAtEnd'])
    if ($zoomResult['status'] -ne 'pass') {
        Write-Output ('  reason: ' + [string]$zoomResult['reason'])
    }

    $cleanupStatus = ([string]$cleanupResult['status']).ToUpperInvariant()
    $trackedText = (@($cleanupResult['trackedProcessIds']) -join ', ')
    $residualText = (@($cleanupResult['residualRookieviewProcessIds']) -join ', ')
    Write-Output ('[cleanup] {0} - trackedPids=[{1}], residualRookieviewPids=[{2}]' -f $cleanupStatus, $trackedText, $residualText)
    if ($cleanupResult['status'] -ne 'pass') {
        Write-Output ('  reason: ' + [string]$cleanupResult['reason'])
    }

    Write-Output ('OVERALL: {0} ({1}/4 checks passed)' -f $overallStatus.ToUpperInvariant(), $checksPassed)
    if (-not $jsonWriteError) {
        Write-Output ('Wrote JSON: ' + $OutPath)
    }
} finally {
    if (Test-Path -LiteralPath $tempDir) {
        Remove-Item -LiteralPath $tempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($jsonWriteError) { exit 2 }
if ($overallPass) { exit 0 }
exit 1
