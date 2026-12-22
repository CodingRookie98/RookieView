#requires -Version 5.1
<#
.SYNOPSIS
    RookieView v0.1.0 thin smoke acceptance harness: T-03 first frame, T-05 PeakWorkingSet64,
    T-06 Ctrl+Wheel zoom / drag pan / [rv-render] frame pacing, and Esc default process exit.
#>
[CmdletBinding()]
param(
    [string]$Exe = 'target/release/rookieview.exe',
    [string]$Sample = 'docs/project/evidence/s0/sample_24mp.jpg',
    [ValidateRange(1, 20)][int]$Runs = 3,
    [string]$OutFile = 'scripts/qa/out/v010-smoke.json',
    [ValidateRange(1, 600000)][int]$TimeoutMs = 30000,
    [ValidateRange(1, 1000)][int]$PollMs = 10,
    [ValidateRange(0, 600000)][int]$CooldownMs = 0
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$T03MedianLimitMs = 1000.0
$T03WorstLimitMs = 1500.0
$T05PeakLimitBytes = [int64]512 * 1024 * 1024
$T06FrameP95LimitMs = 16.7

. (Join-Path $PSScriptRoot 'common.ps1')

$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$script:TrackedProcessIds = New-Object System.Collections.ArrayList
$script:FirstFrameRegex = [regex]::new('(?m)^\[rv-timing\]\s+first_frame_with_image\b.*?\bt=([0-9]+(?:\.[0-9]+)?)ms')
$script:ZoomRegex = [regex]::new('\[rv-zoom\]\s+zoom=([-+]?[0-9]*\.?[0-9]+(?:[eE][-+]?[0-9]+)?)')
$script:PanRegex = [regex]::new('\[rv-pan\]\s+offset_x=')
$script:RenderRegex = [regex]::new('\[rv-render\]\s+backend=(\S+)\s+frame_ms=([0-9]+(?:\.[0-9]+)?)')

function New-1440pSamplePng {
    param([string]$OutPath)
    try {
        Add-Type -AssemblyName System.Drawing -ErrorAction Stop
        $bmp = New-Object System.Drawing.Bitmap 2560, 1440
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.Clear([System.Drawing.Color]::FromArgb(255, 36, 72, 118))
        $brush = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 220, 180, 64))
        $g.FillRectangle($brush, 320, 240, 1920, 960)
        $brush.Dispose()
        $g.Dispose()
        $bmp.Save($OutPath, [System.Drawing.Imaging.ImageFormat]::Png)
        $bmp.Dispose()
        return (Test-Path -LiteralPath $OutPath -PathType Leaf)
    } catch {
        return $false
    }
}

function ConvertTo-InvariantDouble {
    param([string]$Text)
    return [double]::Parse($Text, [System.Globalization.NumberStyles]::Float, [System.Globalization.CultureInfo]::InvariantCulture)
}

function Get-Percentile {
    param([double[]]$Values, [double]$Fraction)
    if ($Values.Count -eq 0) { return $null }
    $sorted = @($Values | Sort-Object)
    $idx = [int][math]::Ceiling($sorted.Count * $Fraction) - 1
    if ($idx -lt 0) { $idx = 0 }
    if ($idx -ge $sorted.Count) { $idx = $sorted.Count - 1 }
    return [math]::Round([double]$sorted[$idx], 3)
}

function Get-Median {
    param([double[]]$Values)
    if ($Values.Count -eq 0) { return $null }
    $sorted = @($Values | Sort-Object)
    $mid = [int][math]::Floor($sorted.Count / 2)
    if (($sorted.Count % 2) -eq 1) { return [math]::Round([double]$sorted[$mid], 3) }
    return [math]::Round((([double]$sorted[$mid - 1] + [double]$sorted[$mid]) / 2.0), 3)
}

function Start-RvDefault {
    param([string]$ExePath, [string]$ArgPath, [string]$StdOutPath, [string]$StdErrPath)
    $prev = [System.Environment]::GetEnvironmentVariable('RV_TIMING', 'Process')
    try {
        [System.Environment]::SetEnvironmentVariable('RV_TIMING', '1', 'Process')
        $proc = Start-Process -FilePath $ExePath -ArgumentList ('"' + $ArgPath + '"') -PassThru -RedirectStandardOutput $StdOutPath -RedirectStandardError $StdErrPath -ErrorAction Stop
        [void]$proc.Handle
        Add-TrackedProcessId -ProcessId $proc.Id
        return $proc
    } finally {
        [System.Environment]::SetEnvironmentVariable('RV_TIMING', $prev, 'Process')
    }
}

Initialize-QaNativeMethods

$ExePath = Resolve-RepoPath -Path $Exe -BaseDir $RepoRoot
$SamplePath = Resolve-RepoPath -Path $Sample -BaseDir $RepoRoot
$OutPath = Resolve-RepoPath -Path $OutFile -BaseDir $RepoRoot
if (-not (Test-Path -LiteralPath $ExePath -PathType Leaf)) { throw "Executable not found: $ExePath" }
if (-not (Test-Path -LiteralPath $SamplePath -PathType Leaf)) { throw "Sample not found: $SamplePath" }

$preexistingIds = @((Get-RookieviewProcesses) | ForEach-Object { $_.Id })
$tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ('rookieview-v010-smoke-' + [Guid]::NewGuid().ToString('N'))
[void](New-Item -ItemType Directory -Path $tempDir -Force)

$t03Values = New-Object System.Collections.Generic.List[double]
$t05Peaks = New-Object System.Collections.Generic.List[int64]
$launchRuns = @()
$interactiveResult = $null
$cleanupPass = $false
$overallPass = $false

try {
    # 1. T-03 first frame & T-05 peak working set across $Runs default launches
    for ($i = 1; $i -le $Runs; $i++) {
        $stdoutPath = Join-Path $tempDir ("launch{0}.stdout.txt" -f $i)
        $stderrPath = Join-Path $tempDir ("launch{0}.stderr.txt" -f $i)
        $proc = $null
        $ffMs = $null
        $wallMs = $null
        $peakBytes = [int64]0
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        try {
            $proc = Start-RvDefault -ExePath $ExePath -ArgPath $SamplePath -StdOutPath $stdoutPath -StdErrPath $stderrPath
            while ($sw.ElapsedMilliseconds -lt $TimeoutMs) {
                $errTxt = Read-SharedText -Path $stderrPath
                $m = $script:FirstFrameRegex.Match($errTxt)
                if ($m.Success) {
                    $ffMs = ConvertTo-InvariantDouble -Text $m.Groups[1].Value
                    $wallMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 1)
                    $t03Values.Add($ffMs)
                    break
                }
                if (-not (Test-ProcessAlive -Process $proc)) { break }
                Start-Sleep -Milliseconds $PollMs
            }
            if ($null -ne $ffMs) {
                Start-Sleep -Milliseconds 150
                try {
                    $proc.Refresh()
                    $peakBytes = [int64]$proc.PeakWorkingSet64
                    $t05Peaks.Add($peakBytes)
                } catch { }
            }
        } finally {
            if ($null -ne $proc) {
                [void](Stop-HarnessProcess -Process $proc)
                try { $proc.Dispose() } catch { }
            }
        }
        $rawStderr = if (Test-Path -LiteralPath $stderrPath) { Read-SharedText -Path $stderrPath } else { '' }
        $timingEvents = @(
            [regex]::Matches($rawStderr, '(?m)^\[rv-timing\]\s+(.+?)\s*$') |
                ForEach-Object { $_.Groups[1].Value }
        )
        $launchRuns += [ordered]@{
            run = $i
            firstFrameMs = $ffMs
            wallSpawnToFirstFrameMs = $wallMs
            peakWorkingSetMiB = [math]::Round($peakBytes / 1048576.0, 2)
            timingEvents = $timingEvents
            rawStderr = $rawStderr
        }
        if ($CooldownMs -gt 0 -and $i -lt $Runs) {
            Start-Sleep -Milliseconds $CooldownMs
        }
    }

    $t03Arr = $t03Values.ToArray()
    $t03Median = Get-Median -Values $t03Arr
    $t03Worst = if ($t03Arr.Count -gt 0) { [math]::Round([double](($t03Arr | Measure-Object -Maximum).Maximum), 3) } else { $null }
    $t05MaxBytes = if ($t05Peaks.Count -gt 0) { [int64](($t05Peaks.ToArray() | Measure-Object -Maximum).Maximum) } else { [int64]0 }
    $t05MaxMiB = [math]::Round($t05MaxBytes / 1048576.0, 2)

    $t03Pass = ($t03Arr.Count -eq $Runs -and $null -ne $t03Median -and $t03Median -le $T03MedianLimitMs -and $t03Worst -le $T03WorstLimitMs)
    $t05Pass = ($t05Peaks.Count -eq $Runs -and $t05MaxBytes -gt 0 -and $t05MaxBytes -le $T05PeakLimitBytes)

    # 2. T-06 Ctrl+Wheel zoom, drag pan, [rv-render] pacing on 1440p/sample, and Esc default exit
    $t06Sample = Join-Path $tempDir 'sample_1440p.png'
    if (-not (New-1440pSamplePng -OutPath $t06Sample)) {
        $t06Sample = $SamplePath
    }
    $iStdout = Join-Path $tempDir 'interactive.stdout.txt'
    $iStderr = Join-Path $tempDir 'interactive.stderr.txt'
    $proc = $null
    $escExitCode = $null
    $escExitedCleanly = $false
    $firstFrameSeen = $false
    $handle = [IntPtr]::Zero
    try {
        $proc = Start-RvDefault -ExePath $ExePath -ArgPath $t06Sample -StdOutPath $iStdout -StdErrPath $iStderr
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        while ($sw.ElapsedMilliseconds -lt $TimeoutMs) {
            $errTxt = Read-SharedText -Path $iStderr
            if (-not $firstFrameSeen -and $script:FirstFrameRegex.IsMatch($errTxt)) {
                $firstFrameSeen = $true
            }
            $handle = Get-MainWindowHandleSafe -Process $proc
            if ($firstFrameSeen -and $handle -ne [IntPtr]::Zero) { break }
            if (-not (Test-ProcessAlive -Process $proc)) { break }
            Start-Sleep -Milliseconds $PollMs
        }

        if ($firstFrameSeen -and $handle -ne [IntPtr]::Zero -and (Test-ProcessAlive -Process $proc)) {
            # Wait for background WgpuGpuContext::new() to finish and emit at least one GPU frame
            $gpuWaitSw = [System.Diagnostics.Stopwatch]::StartNew()
            while ($gpuWaitSw.ElapsedMilliseconds -lt 5000) {
                $errTxt = Read-SharedText -Path $iStderr
                $hasGpu = $false
                foreach ($m in $script:RenderRegex.Matches($errTxt)) {
                    if ($m.Groups[1].Value -ne 'cpu-fallback') { $hasGpu = $true; break }
                }
                if ($hasGpu) { break }
                if (-not (Test-ProcessAlive -Process $proc)) { break }
                Start-Sleep -Milliseconds 25
            }

            [void][RvQa.NativeMethods]::ForceForeground($handle)
            $rect = New-Object RvQa.RECT
            [void][RvQa.NativeMethods]::GetClientRect($handle, [ref]$rect)
            $pt = New-Object RvQa.POINT
            $pt.X = [int](($rect.Left + $rect.Right) / 2)
            $pt.Y = [int](($rect.Top + $rect.Bottom) / 2)
            [void][RvQa.NativeMethods]::ClientToScreen($handle, [ref]$pt)
            [void][RvQa.NativeMethods]::SetCursorPos($pt.X, $pt.Y)
            Start-Sleep -Milliseconds 80

            # Ctrl+Wheel zoom in (4x) so image overflows viewport for panning
            [RvQa.NativeMethods]::keybd_event(0x11, 0x1D, 0, [UIntPtr]::Zero)
            Start-Sleep -Milliseconds 30
            foreach ($delta in @(120, 120, 120, 120)) {
                [void][RvQa.NativeMethods]::ForceForeground($handle)
                [void][RvQa.NativeMethods]::SetCursorPos($pt.X, $pt.Y)
                [RvQa.NativeMethods]::mouse_event([RvQa.NativeMethods]::MOUSEEVENTF_WHEEL, 0, 0, $delta, [UIntPtr]::Zero)
                Start-Sleep -Milliseconds 50
            }
            [RvQa.NativeMethods]::keybd_event(0x11, 0x1D, [RvQa.NativeMethods]::KEYEVENTF_KEYUP, [UIntPtr]::Zero)
            Start-Sleep -Milliseconds 120

            # Left-drag pan while zoomed in
            [void][RvQa.NativeMethods]::ForceForeground($handle)
            [void][RvQa.NativeMethods]::SetCursorPos($pt.X, $pt.Y)
            [RvQa.NativeMethods]::mouse_event([RvQa.NativeMethods]::MOUSEEVENTF_LEFTDOWN, 0, 0, 0, [UIntPtr]::Zero)
            for ($step = 1; $step -le 6; $step++) {
                [void][RvQa.NativeMethods]::SetCursorPos($pt.X + ($step * 12), $pt.Y + ($step * 8))
                Start-Sleep -Milliseconds 25
            }
            [RvQa.NativeMethods]::mouse_event([RvQa.NativeMethods]::MOUSEEVENTF_LEFTUP, 0, 0, 0, [UIntPtr]::Zero)
            Start-Sleep -Milliseconds 120

            # Ctrl+Wheel zoom back out (4x)
            [RvQa.NativeMethods]::keybd_event(0x11, 0x1D, 0, [UIntPtr]::Zero)
            Start-Sleep -Milliseconds 30
            foreach ($delta in @(-120, -120, -120, -120)) {
                [void][RvQa.NativeMethods]::ForceForeground($handle)
                [void][RvQa.NativeMethods]::SetCursorPos($pt.X, $pt.Y)
                [RvQa.NativeMethods]::mouse_event([RvQa.NativeMethods]::MOUSEEVENTF_WHEEL, 0, 0, $delta, [UIntPtr]::Zero)
                Start-Sleep -Milliseconds 50
            }
            [RvQa.NativeMethods]::keybd_event(0x11, 0x1D, [RvQa.NativeMethods]::KEYEVENTF_KEYUP, [UIntPtr]::Zero)
            Start-Sleep -Milliseconds 160

            # Default Esc exit
            [void][RvQa.NativeMethods]::ForceForeground($handle)
            [RvQa.NativeMethods]::PressKey(0x1B, 0x01, $false)
            if ($proc.WaitForExit(5000)) {
                $escExitedCleanly = $true
                $escExitCode = $proc.ExitCode
            }
        }
    } finally {
        if ($null -ne $proc) {
            [void](Stop-HarnessProcess -Process $proc)
            try { $proc.Dispose() } catch { }
        }
    }

    $iErrText = Read-SharedText -Path $iStderr
    $zoomVals = New-Object System.Collections.Generic.List[string]
    foreach ($m in $script:ZoomRegex.Matches($iErrText)) {
        [void]$zoomVals.Add($m.Groups[1].Value)
    }
    $distinctZooms = @($zoomVals | Select-Object -Unique).Count
    $panCount = $script:PanRegex.Matches($iErrText).Count

    $allFrameMs = New-Object System.Collections.Generic.List[double]
    $gpuFrameMs = New-Object System.Collections.Generic.List[double]
    $backends = New-Object System.Collections.Generic.List[string]
    foreach ($m in $script:RenderRegex.Matches($iErrText)) {
        $backend = $m.Groups[1].Value
        $ms = ConvertTo-InvariantDouble -Text $m.Groups[2].Value
        [void]$backends.Add($backend)
        $allFrameMs.Add($ms)
        if ($backend -ne 'cpu-fallback') { $gpuFrameMs.Add($ms) }
    }
    $uniqueBackends = @($backends | Select-Object -Unique)
    $allP95 = Get-Percentile -Values ($allFrameMs.ToArray()) -Fraction 0.95
    $gpuArr = $gpuFrameMs.ToArray()
    $gpuP95 = Get-Percentile -Values $gpuArr -Fraction 0.95
    $gpuSteadyArr = if ($gpuArr.Count -gt 1) { @($gpuArr[1..($gpuArr.Count - 1)]) } else { $gpuArr }
    $gpuSteadyP95 = Get-Percentile -Values $gpuSteadyArr -Fraction 0.95
    $activeP95 = if ($null -ne $gpuSteadyP95) { $gpuSteadyP95 } else { $allP95 }

    $zoomPass = ($distinctZooms -ge 2)
    $panPass = ($panCount -ge 1)
    $renderPass = ($allFrameMs.Count -ge 1 -and $null -ne $activeP95 -and $activeP95 -le $T06FrameP95LimitMs)
    $escPass = ($escExitedCleanly -and $escExitCode -eq 0)

    # 3. Cleanup check
    $residual = @(Get-RookieviewProcesses | Where-Object { $preexistingIds -notcontains $_.Id })
    $cleanupPass = ($residual.Count -eq 0)

    $interactiveResult = [ordered]@{
        samplePath = $t06Sample
        backendsObserved = $uniqueBackends
        renderFramesObserved = $allFrameMs.Count
        gpuFramesObserved = $gpuFrameMs.Count
        frameMsP95All = $allP95
        frameMsP95Gpu = $gpuP95
        frameMsP95GpuSteady = $gpuSteadyP95
        distinctZoomValues = $distinctZooms
        panEvents = $panCount
        escExitedCleanly = $escExitedCleanly
        escExitCode = $escExitCode
        zoomPass = $zoomPass
        panPass = $panPass
        renderPacingPass = $renderPass
        escExitPass = $escPass
    }

    $overallPass = ($t03Pass -and $t05Pass -and $zoomPass -and $panPass -and $renderPass -and $escPass -and $cleanupPass)

    $report = [ordered]@{
        schema = 'rookieview-v010-smoke/v1'
        generatedAtUtc = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
        overallPass = $overallPass
        t03 = [ordered]@{ pass = $t03Pass; medianMs = $t03Median; worstMs = $t03Worst; limitMedianMs = $T03MedianLimitMs; runs = $launchRuns }
        t05 = [ordered]@{ pass = $t05Pass; maxPeakWorkingSetMiB = $t05MaxMiB; limitMiB = 512 }
        t06 = $interactiveResult
        cleanupPass = $cleanupPass
    }

    $outDir = Split-Path -Parent $OutPath
    if (-not (Test-Path -LiteralPath $outDir)) { [void](New-Item -ItemType Directory -Path $outDir -Force) }
    $utf8NoBom = [System.Text.UTF8Encoding]::new($false)
    [System.IO.File]::WriteAllText($OutPath, ($report | ConvertTo-Json -Depth 10) + [Environment]::NewLine, $utf8NoBom)

    Write-Output ''
    Write-Output '=== RookieView v0.1.0 Smoke ==='
    Write-Output ('[T-03] pass={0} median={1}ms worst={2}ms (limit<=1000ms)' -f $t03Pass, $t03Median, $t03Worst)
    Write-Output ('[T-05] pass={0} maxPeak={1} MiB (limit<=512 MiB)' -f $t05Pass, $t05MaxMiB)
    Write-Output ('[T-06] renderPass={0} backends=[{1}] frames={2} (gpu={3}) p95All={4}ms p95Gpu={5}ms p95GpuSteady={6}ms (limit<=16.7ms)' -f $renderPass, ($uniqueBackends -join ', '), $allFrameMs.Count, $gpuFrameMs.Count, $allP95, $gpuP95, $gpuSteadyP95)
    Write-Output ('[Input] zoomPass={0} (distinct={1}) panPass={2} (events={3}) escPass={4} (exit={5})' -f $zoomPass, $distinctZooms, $panPass, $panCount, $escPass, $escExitCode)
    Write-Output ('[Cleanup] pass={0} residual={1}' -f $cleanupPass, $residual.Count)
    Write-Output ('OVERALL: {0}' -f ($(if ($overallPass) { 'PASS' } else { 'FAIL' })))
} finally {
    if (Test-Path -LiteralPath $tempDir) {
        Remove-Item -LiteralPath $tempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($overallPass) { exit 0 }
exit 1
