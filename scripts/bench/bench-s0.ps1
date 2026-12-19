#requires -Version 5.1
<#
.SYNOPSIS
    RookieView S0 local benchmark harness (launch -> MainWindowHandle, 24MP launch, rv-image decode).
.DESCRIPTION
    Measures observable Windows process timings only. See scripts/bench/README.md for scope and caveats.
    ASCII-only source so both Windows PowerShell 5.1 and PowerShell 7 parse it identically.
#>
[CmdletBinding()]
param(
    [string]$Exe = 'target/release/rookieview.exe',
    [string]$Sample = 'docs/project/evidence/s0/sample_24mp.jpg',
    [ValidateRange(1, 100)]
    [int]$Runs = 3,
    [string]$OutFile = 'scripts/bench/out/bench-s0.json',
    [ValidateRange(1, 1000)]
    [int]$PollMs = 10,
    [ValidateRange(1, 600000)]
    [int]$TimeoutMs = 30000,
    [ValidateRange(0, 600000)]
    [int]$SettleMs = 2000
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$BuildCommand = 'cmd.exe /d /c call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && %USERPROFILE%\.cargo\bin\cargo.exe build --release -p rv-image --example bench'

function Resolve-RepoPath {
    param([string]$Path, [string]$BaseDir)
    if ([string]::IsNullOrWhiteSpace($Path)) { throw 'Path must not be empty.' }
    if ([System.IO.Path]::IsPathRooted($Path)) { return [System.IO.Path]::GetFullPath($Path) }
    return [System.IO.Path]::GetFullPath((Join-Path $BaseDir $Path))
}

function Get-Statistics {
    param([object[]]$Values)
    $nums = @()
    foreach ($v in @($Values)) { $nums += [double]$v }
    $count = $nums.Count
    if ($count -eq 0) {
        return [pscustomobject]@{ count = 0; medianMs = $null; minMs = $null; maxMs = $null }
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
        maxMs    = [math]::Round([double]$sorted[$sorted.Count - 1], 3)
    }
}

function Measure-Launch {
    param(
        [string]$ExePath,
        [string]$SamplePath,
        [string]$Mode,
        [int]$Index,
        [int]$PollMs,
        [int]$TimeoutMs,
        [int]$SettleMs
    )

    $proc = $null
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    if ($SamplePath) {
        $quotedSample = '"' + $SamplePath + '"'
        $proc = Start-Process -FilePath $ExePath -ArgumentList $quotedSample -PassThru -ErrorAction Stop
    } else {
        $proc = Start-Process -FilePath $ExePath -PassThru -ErrorAction Stop
    }

    $hit = $false
    $processExited = $false
    $exitCode = $null
    $windowMs = $null
    $handle = [int64]0
    $wsAtWindow = $null
    $peakSampled = [int64]0
    $wsEnd = $null
    $peakOs = $null
    $privateEnd = $null
    $settleDeadlineMs = $null

    try {
        while ($true) {
            try { $proc.Refresh() } catch { }
            if ($proc.HasExited) {
                $processExited = $true
                try { $exitCode = $proc.ExitCode } catch { $exitCode = $null }
                break
            }

            $ws = [int64]$proc.WorkingSet64
            if ($ws -gt $peakSampled) { $peakSampled = $ws }

            if (-not $hit) {
                $h = [int64]$proc.MainWindowHandle
                if ($h -ne 0) {
                    $hit = $true
                    $handle = $h
                    $windowMs = $sw.Elapsed.TotalMilliseconds
                    $wsAtWindow = $ws
                    $settleDeadlineMs = $windowMs + $SettleMs
                } elseif ($sw.ElapsedMilliseconds -ge $TimeoutMs) {
                    break
                }
            }

            if ($hit -and ($sw.Elapsed.TotalMilliseconds -ge $settleDeadlineMs)) { break }
            Start-Sleep -Milliseconds $PollMs
        }

        if (-not $processExited) {
            try {
                $proc.Refresh()
                if (-not $proc.HasExited) {
                    $ws = [int64]$proc.WorkingSet64
                    if ($ws -gt $peakSampled) { $peakSampled = $ws }
                    $wsEnd = $ws
                    $peakOs = [int64]$proc.PeakWorkingSet64
                    $privateEnd = [int64]$proc.PrivateMemorySize64
                } else {
                    $processExited = $true
                    try { $exitCode = $proc.ExitCode } catch { $exitCode = $null }
                }
            } catch { }
        }
    } finally {
        $sw.Stop()
        if ($null -ne $proc) {
            try {
                if (-not $proc.HasExited) {
                    $proc.Kill()
                    [void]$proc.WaitForExit(5000)
                }
            } catch { }
            try { $proc.Dispose() } catch { }
        }
    }

    if (-not $hit) {
        if ($processExited) {
            throw ('Mode {0} run {1}: process exited before MainWindowHandle became non-zero (exit code {2}).' -f $Mode, $Index, $exitCode)
        }
        throw ('Mode {0} run {1}: timed out after {2} ms without a non-zero MainWindowHandle.' -f $Mode, $Index, $TimeoutMs)
    }

    return [pscustomobject]@{
        index = $Index
        mode = $Mode
        windowMs = [math]::Round($windowMs, 3)
        mainWindowHandle = $handle
        workingSet64AtWindowBytes = $wsAtWindow
        workingSet64PeakSampledBytes = $peakSampled
        peakWorkingSet64Bytes = $peakOs
        workingSet64AfterSettleBytes = $wsEnd
        privateMemorySize64AfterSettleBytes = $privateEnd
        exitedDuringSettle = $processExited
        processExitCode = $exitCode
    }
}

function Invoke-DecodeBench {
    param([string]$BenchExe, [string]$SamplePath)
    if (-not (Test-Path -LiteralPath $BenchExe -PathType Leaf)) {
        return [pscustomobject]@{
            status = 'missing'
            benchExe = $BenchExe
            buildCommand = $BuildCommand
            exitCode = $null
            rawOutput = @()
            stderr = @()
            iterations = @()
            count = 0
            medianMs = $null
            minMs = $null
            maxMs = $null
        }
    }

    # Use .NET ProcessStartInfo directly: PowerShell's call operator can treat a native .exe as a
    # document when PATHEXT is missing (for example under a stripped service environment).
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $BenchExe
    $psi.Arguments = '"' + $SamplePath + '"'
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $benchProc = [System.Diagnostics.Process]::Start($psi)
    try {
        $stdoutText = $benchProc.StandardOutput.ReadToEnd()
        $stderrText = $benchProc.StandardError.ReadToEnd()
        $benchProc.WaitForExit()
        $exitCode = $benchProc.ExitCode
    } finally {
        $benchProc.Dispose()
    }
    $lines = @($stdoutText -split "\r?\n" | Where-Object { $_ -ne '' })
    $errLines = @($stderrText -split "\r?\n" | Where-Object { $_ -ne '' })
    if ($exitCode -ne 0) {
        throw ('bench.exe exited with code {0}: {1}' -f $exitCode, (@($lines + $errLines) -join ' | '))
    }

    $iterations = @()
    $pattern = '^\s*run\s+(\d+):\s+(\d+)x(\d+)\s+(\d+)\s*ms\s*$'
    foreach ($line in $lines) {
        $m = [regex]::Match($line, $pattern)
        if ($m.Success) {
            $iterations += [pscustomobject]@{
                run = [int]$m.Groups[1].Value
                width = [int]$m.Groups[2].Value
                height = [int]$m.Groups[3].Value
                ms = [int]$m.Groups[4].Value
            }
        }
    }
    if ($iterations.Count -eq 0) {
        throw ('Could not parse any decode result from bench.exe output: {0}' -f ($lines -join ' | '))
    }

    $stats = Get-Statistics -Values (@($iterations | ForEach-Object { [double]$_.ms }))
    return [pscustomobject]@{
        status = 'ok'
        benchExe = $BenchExe
        buildCommand = $BuildCommand
        exitCode = $exitCode
        rawOutput = @($lines)
        stderr = @($errLines)
        iterations = @($iterations)
        count = $stats.count
        medianMs = $stats.medianMs
        minMs = $stats.minMs
        maxMs = $stats.maxMs
    }
}

function Format-Mib {
    param($Bytes)
    if ($null -eq $Bytes) { return '-' }
    return ('{0:F1}' -f ([double]$Bytes / 1MB))
}

function Show-RunTable {
    param([object[]]$RunRows)
    $rows = @()
    foreach ($r in $RunRows) {
        $rows += [pscustomobject]@{
            Mode = $r.mode
            Run = $r.index
            'Window(ms)' = ('{0:F1}' -f [double]$r.windowMs)
            'WS@win(MiB)' = (Format-Mib $r.workingSet64AtWindowBytes)
            'PeakWS(MiB)' = (Format-Mib $r.peakWorkingSet64Bytes)
            'WS@end(MiB)' = (Format-Mib $r.workingSet64AfterSettleBytes)
        }
    }
    Write-Output (($rows | Format-Table -AutoSize | Out-String -Width 200).TrimEnd())
}

# --- resolve inputs and output ---
$ExePath = Resolve-RepoPath -Path $Exe -BaseDir $RepoRoot
$SamplePath = Resolve-RepoPath -Path $Sample -BaseDir $RepoRoot
$OutPath = Resolve-RepoPath -Path $OutFile -BaseDir $RepoRoot
if (-not (Test-Path -LiteralPath $ExePath -PathType Leaf)) {
    throw ('Release executable not found: {0}. Build it first or pass -Exe <path>.' -f $ExePath)
}
if (-not (Test-Path -LiteralPath $SamplePath -PathType Leaf)) {
    throw ('Sample image not found: {0}. Pass -Sample <path>.' -f $SamplePath)
}
$exeInfo = Get-Item -LiteralPath $ExePath
$sampleInfo = Get-Item -LiteralPath $SamplePath

$hostInfo = [ordered]@{
    machineName = [System.Environment]::MachineName
    osVersion = [System.Environment]::OSVersion.VersionString
    psVersion = $PSVersionTable.PSVersion.ToString()
    logicalProcessors = [System.Environment]::ProcessorCount
    is64BitProcess = [System.Environment]::Is64BitProcess
}
try {
    $osInfo = Get-CimInstance -ClassName Win32_OperatingSystem -ErrorAction Stop
    $hostInfo['osCaption'] = [string]$osInfo.Caption
    $hostInfo['totalVisibleMemoryBytes'] = ([int64]$osInfo.TotalVisibleMemorySize) * [int64]1024
} catch { }

Write-Output '=== RookieView S0 local benchmark ==='
Write-Output ('repoRoot : {0}' -f $RepoRoot)
Write-Output ('exe      : {0} ({1:N0} bytes)' -f $ExePath, [int64]$exeInfo.Length)
Write-Output ('sample   : {0} ({1:N0} bytes)' -f $SamplePath, [int64]$sampleInfo.Length)
Write-Output ('settings : runs={0} poll={1}ms timeout={2}ms settle={3}ms' -f $Runs, $PollMs, $TimeoutMs, $SettleMs)

# --- [1] no-arg launch: cold first, then warm ---
Write-Output ''
Write-Output '[1] no-arg launch -> MainWindowHandle != 0'
$coldRun = Measure-Launch -ExePath $ExePath -SamplePath '' -Mode 'cold' -Index 1 -PollMs $PollMs -TimeoutMs $TimeoutMs -SettleMs $SettleMs
$warmRuns = @()
for ($i = 1; $i -le $Runs; $i++) {
    $warmRuns += Measure-Launch -ExePath $ExePath -SamplePath '' -Mode 'warm' -Index $i -PollMs $PollMs -TimeoutMs $TimeoutMs -SettleMs $SettleMs
}
$warmStats = Get-Statistics -Values (@($warmRuns | ForEach-Object { [double]$_.windowMs }))
Show-RunTable -RunRows (@($coldRun) + @($warmRuns))

# --- [2] 24MP launch ---
Write-Output ''
Write-Output '[2] 24MP launch -> MainWindowHandle != 0'
$imageRuns = @()
for ($i = 1; $i -le $Runs; $i++) {
    $imageRuns += Measure-Launch -ExePath $ExePath -SamplePath $SamplePath -Mode 'image24mp' -Index $i -PollMs $PollMs -TimeoutMs $TimeoutMs -SettleMs $SettleMs
}
$imageStats = Get-Statistics -Values (@($imageRuns | ForEach-Object { [double]$_.windowMs }))
Show-RunTable -RunRows $imageRuns

# --- [3] rv-image decode example ---
$exeDir = Split-Path -Parent $ExePath
$benchExe = Join-Path (Join-Path $exeDir 'examples') 'bench.exe'
Write-Output ''
Write-Output ('[3] rv-image decode 24MP (bench example): {0}' -f $benchExe)
$decode = Invoke-DecodeBench -BenchExe $benchExe -SamplePath $SamplePath
if ($decode.status -eq 'ok') {
    foreach ($it in $decode.iterations) {
        Write-Output ('  run {0}: {1}x{2} {3} ms' -f $it.run, $it.width, $it.height, $it.ms)
    }
} else {
    Write-Output ('  MISSING: {0}' -f $benchExe)
    Write-Output '  Build the bench example first (activate MSVC, then cargo):'
    Write-Output ('    ' + $BuildCommand)
}

# --- summary table ---
Write-Output ''
Write-Output 'Summary (window = launch -> first non-zero MainWindowHandle; NOT first-frame display)'
$summaryRows = @(
    [pscustomobject]@{
        Metric = 'no-arg warm launch'
        n = $warmStats.count
        'Median(ms)' = ('{0:F1}' -f [double]$warmStats.medianMs)
        'Min(ms)' = ('{0:F1}' -f [double]$warmStats.minMs)
        'Max(ms)' = ('{0:F1}' -f [double]$warmStats.maxMs)
    },
    [pscustomobject]@{
        Metric = '24MP arg launch'
        n = $imageStats.count
        'Median(ms)' = ('{0:F1}' -f [double]$imageStats.medianMs)
        'Min(ms)' = ('{0:F1}' -f [double]$imageStats.minMs)
        'Max(ms)' = ('{0:F1}' -f [double]$imageStats.maxMs)
    }
)
if ($decode.status -eq 'ok') {
    $summaryRows += [pscustomobject]@{
        Metric = 'rv-image decode 24MP (bench.exe)'
        n = $decode.count
        'Median(ms)' = ('{0:F1}' -f [double]$decode.medianMs)
        'Min(ms)' = ('{0:F1}' -f [double]$decode.minMs)
        'Max(ms)' = ('{0:F1}' -f [double]$decode.maxMs)
    }
}
Write-Output (($summaryRows | Format-Table -AutoSize | Out-String -Width 200).TrimEnd())
Write-Output ('no-arg cold first: n=1, {0:F1} ms (single sample; not a median)' -f [double]$coldRun.windowMs)

# --- aggregate memory maxima for 24MP runs ---
$wsAtWinMax = $null
$peakMax = $null
$wsEndMax = $null
foreach ($r in $imageRuns) {
    if ($null -ne $r.workingSet64AtWindowBytes -and ($null -eq $wsAtWinMax -or $r.workingSet64AtWindowBytes -gt $wsAtWinMax)) { $wsAtWinMax = $r.workingSet64AtWindowBytes }
    if ($null -ne $r.peakWorkingSet64Bytes -and ($null -eq $peakMax -or $r.peakWorkingSet64Bytes -gt $peakMax)) { $peakMax = $r.peakWorkingSet64Bytes }
    if ($null -ne $r.workingSet64AfterSettleBytes -and ($null -eq $wsEndMax -or $r.workingSet64AfterSettleBytes -gt $wsEndMax)) { $wsEndMax = $r.workingSet64AfterSettleBytes }
}

# --- write JSON ---
$result = [ordered]@{
    schema = 'rookieview-bench-s0/v1'
    generatedAtUtc = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
    host = $hostInfo
    parameters = [ordered]@{
        exe = $ExePath
        exeBytes = [int64]$exeInfo.Length
        exeLastWriteTimeUtc = $exeInfo.LastWriteTimeUtc.ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
        sample = $SamplePath
        sampleBytes = [int64]$sampleInfo.Length
        runs = $Runs
        pollMs = $PollMs
        timeoutMs = $TimeoutMs
        settleMs = $SettleMs
        outFile = $OutPath
    }
    noArgStart = [ordered]@{
        definition = 'Start-Process with no args -> first non-zero MainWindowHandle. coldFirst is the first launch of this harness invocation; the OS file cache is not flushed.'
        coldFirst = $coldRun
        coldFirstMs = $coldRun.windowMs
        warmRuns = @($warmRuns)
        warmCount = $warmStats.count
        warmMedianMs = $warmStats.medianMs
        warmMinMs = $warmStats.minMs
        warmMaxMs = $warmStats.maxMs
    }
    image24mpStart = [ordered]@{
        definition = 'Start-Process with the sample path as first argument -> first non-zero MainWindowHandle. This is NOT first-frame-visible time.'
        runs = @($imageRuns)
        count = $imageStats.count
        medianMs = $imageStats.medianMs
        minMs = $imageStats.minMs
        maxMs = $imageStats.maxMs
        workingSet64AtWindowMaxBytes = $wsAtWinMax
        peakWorkingSet64MaxBytes = $peakMax
        workingSet64AfterSettleMaxBytes = $wsEndMax
    }
    decode24mp = $decode
    notes = @(
        'windowMs ends when MainWindowHandle first becomes non-zero; it is not an image-display or first-frame time (T-03/T-04 are not measured).',
        'coldFirst means the first no-arg launch of this harness invocation only; this script does not flush the Windows file cache.',
        'All memory fields are bytes. workingSet64PeakSampledBytes is the max of polling samples; peakWorkingSet64Bytes is Process.PeakWorkingSet64 read at the end of the settle window.',
        'The settle window samples memory for settleMs after the window handle is observed; it is excluded from windowMs.',
        'decode24mp runs examples/bench.exe beside -Exe when present; the example currently hardcodes 3 decode_path iterations.'
    )
}

$outDir = Split-Path -Parent $OutPath
if (-not (Test-Path -LiteralPath $outDir)) {
    [void](New-Item -ItemType Directory -Path $outDir -Force)
}
$json = $result | ConvertTo-Json -Depth 12
$utf8NoBom = [System.Text.UTF8Encoding]::new($false)
[System.IO.File]::WriteAllText($OutPath, $json + [Environment]::NewLine, $utf8NoBom)
Write-Output ''
Write-Output ('Wrote JSON: {0}' -f $OutPath)
