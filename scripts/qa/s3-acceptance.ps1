#requires -Version 5.1
<#
.SYNOPSIS
    RookieView S3 local acceptance harness: directory navigation, natural sort, title checks, error protection, cleanup.
.DESCRIPTION
    Repeatable local acceptance checks for the S3 daily-view navigation slice. This script never builds
    anything and never edits source files. It prepares a temporary folder with 12 decodable images,
    launches the supplied release executable with img2.png, reads the top-level window title via
    user32!GetWindowText, injects real keyboard input, exercises missing/corrupt startup paths, and
    checks for residual rookieview processes. Writes JSON and prints a human-readable summary.
    Exit codes: 0 = PASS (all checks), 1 = FAIL (one or more checks), 2 = harness error (JSON could not be written).
    ASCII-only source so Windows PowerShell 5.1 and PowerShell 7 parse it identically.
    See scripts/qa/s3-acceptance.README.md for scope, key assumptions and limitations.
#>
[CmdletBinding()]
param(
    [string]$Exe = 'target/release/rookieview.exe',
    [string]$OutFile = 'scripts/qa/out/s3-acceptance.json',
    [ValidateRange(1, 600000)][int]$TimeoutMs = 15000,
    [ValidateRange(1, 600000)][int]$StepTimeoutMs = 3000,
    [ValidateRange(1, 600000)][int]$ErrorSettleMs = 1000,
    [ValidateRange(1, 1000)][int]$PollMs = 25
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'common.ps1')

$script:TotalImages = 12
$script:StartIndex = 2
$script:StartFileName = 'img2.png'
$script:EmbeddedPngBase64 = 'iVBORw0KGgoAAAANSUhEUgAAAAMAAAACCAIAAAASFvFNAAAAFElEQVR4nGP4z8DAAMZMEOo/AwMAO+wF/S5FekgAAAAASUVORK5CYII='
$script:EmbeddedPngBytes = [Convert]::FromBase64String($script:EmbeddedPngBase64)

# Centralized key map: adjust only this table if the final S3 key bindings differ.
$script:KeyBindings = [ordered]@{
    Last        = @{ Label = 'End';      VirtualKey = 0x23; ScanCode = 0x4F; Extended = $true }
    First       = @{ Label = 'Home';     VirtualKey = 0x24; ScanCode = 0x47; Extended = $true }
    Next        = @{ Label = 'Right';    VirtualKey = 0x27; ScanCode = 0x4D; Extended = $true }
    Previous    = @{ Label = 'Left';     VirtualKey = 0x25; ScanCode = 0x4B; Extended = $true }
    NextTen     = @{ Label = 'PageDown'; VirtualKey = 0x22; ScanCode = 0x51; Extended = $true }
    PreviousTen = @{ Label = 'PageUp';   VirtualKey = 0x21; ScanCode = 0x49; Extended = $true }
}

$script:NavigationSequence = @(
    @{ Action = 'Last';        StepName = 'End -> last';             ExpectedIndex = 12; Description = 'End selects the natural-sort last image.' }
    @{ Action = 'First';       StepName = 'Home -> first';           ExpectedIndex = 1;  Description = 'Home selects the natural-sort first image.' }
    @{ Action = 'Previous';    StepName = 'Left -> previous (wrap)'; ExpectedIndex = 12; Description = 'Left from the first image wraps to the last.' }
    @{ Action = 'Next';        StepName = 'Right -> next (wrap)';    ExpectedIndex = 1;  Description = 'Right from the last image wraps to the first.' }
    @{ Action = 'Next';        StepName = 'Right -> next';           ExpectedIndex = 2;  Description = 'Right advances by one image.' }
    @{ Action = 'Previous';    StepName = 'Left -> previous';        ExpectedIndex = 1;  Description = 'Left moves back by one image.' }
    @{ Action = 'NextTen';     StepName = 'PageDown -> +10';         ExpectedIndex = 11; Description = 'PageDown advances by ten images.' }
    @{ Action = 'PreviousTen'; StepName = 'PageUp -> -10';           ExpectedIndex = 1;  Description = 'PageUp moves back by ten images.' }
)

$script:MixedFixturePlan = @(
    @{ Name = 'img1.jpg';   Source = 'jpeg/rgb_blocks_32x24.jpg';   Format = 'jpg' }
    @{ Name = 'img2.png';   Source = 'png/rgb_3x2.png';             Format = 'png' }
    @{ Name = 'img3.bmp';   Source = 'bmp/rgb_3x2.bmp';             Format = 'bmp' }
    @{ Name = 'img4.webp';  Source = 'webp/lossless_rgb_3x2.webp';  Format = 'webp' }
    @{ Name = 'img5.gif';   Source = 'gif/palette_3x2.gif';         Format = 'gif' }
    @{ Name = 'img6.png';   Source = 'png/rgba_3x2.png';            Format = 'png' }
    @{ Name = 'img7.jpg';   Source = 'jpeg/progressive_rgb_24x16.jpg'; Format = 'jpg' }
    @{ Name = 'img8.bmp';   Source = 'bmp/palette_3x2.bmp';         Format = 'bmp' }
    @{ Name = 'img9.webp';  Source = 'webp/lossy_blocks_16x16.webp'; Format = 'webp' }
    @{ Name = 'img10.gif';  Source = 'gif/transparent_2x2.gif';     Format = 'gif' }
    @{ Name = 'img11.jpeg'; Source = 'jpeg/gray_blocks_16x24.jpeg'; Format = 'jpeg' }
    @{ Name = 'img12.png';  Source = 'png/palette_trns_2x2.png';    Format = 'png' }
)

# Creation order deliberately differs from natural sort order.
$script:CreationOrder = @(2, 10, 1, 12, 3, 11, 4, 9, 5, 8, 6, 7)

$script:IndexRegex = [regex]::new('\[([0-9]+)/([0-9]+)\]')
$script:PanicRegex = [regex]::new('(?i)(panicked at|thread .*? panicked|fatal runtime error|RUST_BACKTRACE)')
$script:StderrErrorRegex = [regex]::new('(?i)(error|fail(?:ed|ure)?|cannot|can''t|unable|not found|no such file|missing|invalid|corrupt|unsupported|decode|open|read|io\b|\u9519\u8bef|\u5931\u8d25|\u65e0\u6cd5|\u4e0d\u5b58\u5728|\u635f\u574f|\u4e0d\u652f\u6301)')
$script:TitleErrorRegex = [regex]::new('(?i)(error|fail(?:ed|ure)?|cannot|can''t|unable|not found|missing|invalid|corrupt|unsupported|\u9519\u8bef|\u5931\u8d25|\u65e0\u6cd5|\u4e0d\u5b58\u5728|\u635f\u574f|\u4e0d\u652f\u6301)')

function Start-RookieViewProcess {
    param([string]$ExePath, [string]$ArgumentPath, [string]$StdOutPath, [string]$StdErrPath)
    $arguments = '--profile=classic "' + $ArgumentPath + '"'
    $proc = Start-Process -FilePath $ExePath -ArgumentList $arguments -PassThru -RedirectStandardOutput $StdOutPath -RedirectStandardError $StdErrPath -ErrorAction Stop
    [void]$proc.Handle  # PS 5.1: cache handle before exit so ExitCode is populated
    Add-TrackedProcessId -ProcessId $proc.Id
    return $proc
}

function Get-TitleValidation {
    param([string]$Title, [string]$ExpectedFile, [int]$ExpectedIndex, [int]$Total)
    $res = [ordered]@{
        valid = $false; reason = $null; title = $Title; filenameFound = $false
        observedIndex = $null; observedTotal = $null
    }
    if ([string]::IsNullOrEmpty($Title)) {
        $res['reason'] = ('title is empty; expected filename "{0}" and index "[{1}/{2}]"' -f $ExpectedFile, $ExpectedIndex, $Total)
        return $res
    }
    $reasons = @()
    $fileOk = ($Title.IndexOf($ExpectedFile, [System.StringComparison]::Ordinal) -ge 0)
    $res['filenameFound'] = $fileOk
    if (-not $fileOk) { $reasons += ('title "{0}" does not contain filename "{1}"' -f $Title, $ExpectedFile) }
    $m = $script:IndexRegex.Match($Title)
    if (-not $m.Success) {
        $reasons += ('title "{0}" does not contain "[i/n]"' -f $Title)
    } else {
        $idx = [int]$m.Groups[1].Value
        $tot = [int]$m.Groups[2].Value
        $res['observedIndex'] = $idx
        $res['observedTotal'] = $tot
        if ($idx -ne $ExpectedIndex -or $tot -ne $Total) {
            $reasons += ('title "{0}" reports [{1}/{2}], expected [{3}/{4}]' -f $Title, $idx, $tot, $ExpectedIndex, $Total)
        }
    }
    if ($reasons.Count -eq 0) {
        $res['valid'] = $true
        $res['reason'] = $null
    } else {
        $res['reason'] = $reasons -join '; '
    }
    return $res
}

function Wait-NavigationStartup {
    param([System.Diagnostics.Process]$Process, [string]$ExpectedFile, [int]$ExpectedIndex, [int]$Total, [int]$TimeoutMs, [int]$PollMs)
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $handle = [IntPtr]::Zero
    $lastTitle = ''
    $lastValidation = $null
    $lastReason = 'main window handle was zero'
    while ($true) {
        if (-not (Test-ProcessAlive -Process $Process)) {
            $exit = Get-ProcessExitCodeSafe -Process $Process
            $sw.Stop()
            return [ordered]@{ status = 'fail'; reason = ('process exited before startup title was observed (exit code {0})' -f [string]$exit); handle = $handle.ToInt64(); title = $lastTitle; observedIndex = $null; observedTotal = $null; validation = $lastValidation; elapsedMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 3) }
        }
        $handle = Get-MainWindowHandleSafe -Process $Process
        if ($handle -ne [IntPtr]::Zero) {
            $lastTitle = [RvQa.NativeMethods]::GetWindowTitle($handle)
            $lastValidation = Get-TitleValidation -Title $lastTitle -ExpectedFile $ExpectedFile -ExpectedIndex $ExpectedIndex -Total $Total
            if ($lastValidation['valid']) {
                $sw.Stop()
                return [ordered]@{ status = 'pass'; reason = $null; handle = $handle.ToInt64(); title = $lastTitle; observedIndex = $lastValidation['observedIndex']; observedTotal = $lastValidation['observedTotal']; validation = $lastValidation; elapsedMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 3) }
            }
            $lastReason = [string]$lastValidation['reason']
        }
        if ($sw.ElapsedMilliseconds -ge $TimeoutMs) { break }
        Start-Sleep -Milliseconds $PollMs
    }
    $sw.Stop()
    $reason = ('timed out after {0}ms waiting for startup title containing "{1}" and "[{2}/{3}]"; observed title="{4}"; last validation: {5}' -f $TimeoutMs, $ExpectedFile, $ExpectedIndex, $Total, $lastTitle, $lastReason)
    return [ordered]@{ status = 'fail'; reason = $reason; handle = $handle.ToInt64(); title = $lastTitle; observedIndex = $null; observedTotal = $null; validation = $lastValidation; elapsedMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 3) }
}

function Wait-TitleForEntry {
    param([System.Diagnostics.Process]$Process, [IntPtr]$Handle, [string]$ExpectedFile, [int]$ExpectedIndex, [int]$Total, [int]$TimeoutMs, [int]$PollMs)
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $lastTitle = ''
    $lastValidation = $null
    $lastReason = 'title was not read'
    while ($true) {
        if (-not (Test-ProcessAlive -Process $Process)) {
            $exit = Get-ProcessExitCodeSafe -Process $Process
            $sw.Stop()
            return [ordered]@{ status = 'fail'; reason = ('process exited while waiting for "{0}" [{1}/{2}] (exit code {3})' -f $ExpectedFile, $ExpectedIndex, $Total, [string]$exit); title = $lastTitle; observedIndex = $null; observedTotal = $null; validation = $lastValidation; elapsedMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 3) }
        }
        $lastTitle = [RvQa.NativeMethods]::GetWindowTitle($Handle)
        $lastValidation = Get-TitleValidation -Title $lastTitle -ExpectedFile $ExpectedFile -ExpectedIndex $ExpectedIndex -Total $Total
        if ($lastValidation['valid']) {
            $sw.Stop()
            return [ordered]@{ status = 'pass'; reason = $null; title = $lastTitle; observedIndex = $lastValidation['observedIndex']; observedTotal = $lastValidation['observedTotal']; validation = $lastValidation; elapsedMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 3) }
        }
        $lastReason = [string]$lastValidation['reason']
        if ($sw.ElapsedMilliseconds -ge $TimeoutMs) { break }
        Start-Sleep -Milliseconds $PollMs
    }
    $sw.Stop()
    $reason = ('timed out after {0}ms waiting for "{1}" at [{2}/{3}]; observed title="{4}"; last validation: {5}' -f $TimeoutMs, $ExpectedFile, $ExpectedIndex, $Total, $lastTitle, $lastReason)
    return [ordered]@{ status = 'fail'; reason = $reason; title = $lastTitle; observedIndex = $null; observedTotal = $null; validation = $lastValidation; elapsedMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 3) }
}

function Initialize-NavigationFocus {
    param([IntPtr]$Handle, [System.Diagnostics.Process]$Process)
    $res = [ordered]@{ attempted = $false; foregroundBefore = $null; foregroundAfter = $null; clientCenter = $null; clickDispatched = $false; reason = $null }
    if (-not (Test-ProcessAlive -Process $Process)) { $res['reason'] = 'process is not alive'; return $res }
    $res['attempted'] = $true
    $fg = [RvQa.NativeMethods]::GetForegroundWindow()
    $res['foregroundBefore'] = $fg.ToInt64()
    if ($fg -ne $Handle) { [void][RvQa.NativeMethods]::ForceForeground($Handle) }
    $fg = [RvQa.NativeMethods]::GetForegroundWindow()
    if ($fg -ne $Handle) { $res['reason'] = 'target window is not foreground after refocus attempt'; return $res }
    $rect = New-Object RvQa.RECT
    if (-not [RvQa.NativeMethods]::GetClientRect($Handle, [ref]$rect)) { $res['reason'] = 'GetClientRect failed'; return $res }
    $width = $rect.Right - $rect.Left
    $height = $rect.Bottom - $rect.Top
    if ($width -le 0 -or $height -le 0) { $res['reason'] = ('window client area is empty ({0}x{1})' -f $width, $height); return $res }
    $pt = New-Object RvQa.POINT
    $pt.X = [int](($rect.Left + $rect.Right) / 2)
    $pt.Y = [int](($rect.Top + $rect.Bottom) / 2)
    if (-not [RvQa.NativeMethods]::ClientToScreen($Handle, [ref]$pt)) { $res['reason'] = 'ClientToScreen failed'; return $res }
    $res['clientCenter'] = [ordered]@{ x = $pt.X; y = $pt.Y }
    if (-not [RvQa.NativeMethods]::SetCursorPos($pt.X, $pt.Y)) { $res['reason'] = 'SetCursorPos failed'; return $res }
    [RvQa.NativeMethods]::mouse_event([RvQa.NativeMethods]::MOUSEEVENTF_LEFTDOWN, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 30
    [RvQa.NativeMethods]::mouse_event([RvQa.NativeMethods]::MOUSEEVENTF_LEFTUP, 0, 0, 0, [UIntPtr]::Zero)
    $res['clickDispatched'] = $true
    Start-Sleep -Milliseconds 100
    $res['foregroundAfter'] = ([RvQa.NativeMethods]::GetForegroundWindow()).ToInt64()
    return $res
}

function Send-MappedKey {
    param([IntPtr]$Handle, [System.Diagnostics.Process]$Process, [string]$Action)
    $spec = $script:KeyBindings[$Action]
    $res = [ordered]@{
        action = $Action; key = [string]$spec['Label']
        virtualKey = ('0x{0:X2}' -f [int]$spec['VirtualKey']); scanCode = ('0x{0:X2}' -f [int]$spec['ScanCode']); extended = [bool]$spec['Extended']
        foregroundBefore = $null; foregroundAfter = $null; refocusAttempts = 0; dispatched = $false; reason = $null
    }
    if (-not (Test-ProcessAlive -Process $Process)) { $res['reason'] = 'process is not alive'; return $res }
    $fg = [RvQa.NativeMethods]::GetForegroundWindow()
    $res['foregroundBefore'] = $fg.ToInt64()
    if ($fg -ne $Handle) {
        $res['refocusAttempts'] = 1
        [void][RvQa.NativeMethods]::ForceForeground($Handle)
        $fg = [RvQa.NativeMethods]::GetForegroundWindow()
    }
    $res['foregroundAfter'] = $fg.ToInt64()
    if ($fg -ne $Handle) { $res['reason'] = 'target window is not foreground after refocus attempt'; return $res }
    [RvQa.NativeMethods]::PressKey([byte]$spec['VirtualKey'], [byte]$spec['ScanCode'], [bool]$spec['Extended'])
    $res['dispatched'] = $true
    return $res
}

function Invoke-NavigationCheck {
    param([string]$ExePath, [string]$ImagesDir, $PlanResult, [string]$TempDir, [int]$TimeoutMs, [int]$StepTimeoutMs, [int]$PollMs)
    $entries = @()
    if ($null -ne $PlanResult -and $PlanResult.Contains('entries')) { $entries = @($PlanResult['entries']) }
    $expectedOrder = @($entries | ForEach-Object { [string]$_['name'] })
    $result = [ordered]@{
        status = 'fail'; reason = $null; fixtureMode = $null
        imagesDirectory = $ImagesDir; startFile = $null; total = $script:TotalImages
        expectedOrder = @($expectedOrder)
        startup = $null; focus = $null; windowHandle = $null; processId = $null
        steps = @(); processAliveAtEnd = $false; exitedEarly = $false; exitCode = $null
        terminatedByHarness = $false; panicDetected = $false; rawStdout = @(); rawStderr = @()
    }
    if ($null -ne $PlanResult -and $PlanResult.Contains('mode')) { $result['fixtureMode'] = [string]$PlanResult['mode'] }
    if (-not (Test-Path -LiteralPath $ExePath -PathType Leaf)) { $result['reason'] = 'executable not found: ' + $ExePath; return $result }
    if ($entries.Count -ne $script:TotalImages) { $result['reason'] = ('expected {0} fixture entries, got {1}' -f $script:TotalImages, $entries.Count); return $result }
    if ([string]$entries[$script:StartIndex - 1]['name'] -ne $script:StartFileName) { $result['reason'] = ('start entry mismatch: expected {0}' -f $script:StartFileName); return $result }
    $startFile = Join-Path $ImagesDir $script:StartFileName
    $result['startFile'] = $startFile
    if (-not (Test-Path -LiteralPath $startFile -PathType Leaf)) { $result['reason'] = 'start image not found: ' + $startFile; return $result }
    $stdoutPath = Join-Path $TempDir 'nav.stdout.txt'
    $stderrPath = Join-Path $TempDir 'nav.stderr.txt'
    $proc = $null
    $handle = [IntPtr]::Zero
    $startup = $null
    $focus = $null
    $steps = @()
    $checkError = $null
    $aliveAtEnd = $false
    $terminatedByHarness = $false
    $exitCode = $null
    try {
        $proc = Start-RookieViewProcess -ExePath $ExePath -ArgumentPath $startFile -StdOutPath $stdoutPath -StdErrPath $stderrPath
        $result['processId'] = $proc.Id
        $startEntry = $entries[$script:StartIndex - 1]
        $startup = Wait-NavigationStartup -Process $proc -ExpectedFile ([string]$startEntry['name']) -ExpectedIndex $script:StartIndex -Total $script:TotalImages -TimeoutMs $TimeoutMs -PollMs $PollMs
        $result['startup'] = $startup
        $handleValue = [int64]$startup['handle']
        if ($handleValue -ne 0) { $handle = [IntPtr]$handleValue; $result['windowHandle'] = $handleValue }
        if ($handleValue -ne 0 -and (Test-ProcessAlive -Process $proc)) {
            $focus = Initialize-NavigationFocus -Handle $handle -Process $proc
            $result['focus'] = $focus
            foreach ($step in $script:NavigationSequence) {
                $stepResult = [ordered]@{
                    stepName = [string]$step['StepName']; description = [string]$step['Description']
                    action = [string]$step['Action']; key = $null; virtualKey = $null; scanCode = $null; extended = $null
                    expectedIndex = [int]$step['ExpectedIndex']; expectedFile = $null
                    status = 'fail'; reason = $null; title = $null; observedIndex = $null; observedTotal = $null
                    dispatched = $false; foregroundBefore = $null; foregroundAfter = $null; refocusAttempts = 0; elapsedMs = $null
                }
                $expectedIndex = [int]$step['ExpectedIndex']
                $expectedFile = [string]$entries[$expectedIndex - 1]['name']
                $stepResult['expectedFile'] = $expectedFile
                if (-not (Test-ProcessAlive -Process $proc)) {
                    $stepResult['reason'] = 'process exited before key injection'
                    $steps += $stepResult
                    break
                }
                $send = Send-MappedKey -Handle $handle -Process $proc -Action ([string]$step['Action'])
                $stepResult['key'] = $send['key']
                $stepResult['virtualKey'] = $send['virtualKey']
                $stepResult['scanCode'] = $send['scanCode']
                $stepResult['extended'] = $send['extended']
                $stepResult['dispatched'] = [bool]$send['dispatched']
                $stepResult['foregroundBefore'] = $send['foregroundBefore']
                $stepResult['foregroundAfter'] = $send['foregroundAfter']
                $stepResult['refocusAttempts'] = [int]$send['refocusAttempts']
                if (-not $send['dispatched']) {
                    $stepResult['reason'] = [string]$send['reason']
                } else {
                    $wait = Wait-TitleForEntry -Process $proc -Handle $handle -ExpectedFile $expectedFile -ExpectedIndex $expectedIndex -Total $script:TotalImages -TimeoutMs $StepTimeoutMs -PollMs $PollMs
                    $stepResult['status'] = [string]$wait['status']
                    $stepResult['reason'] = $wait['reason']
                    $stepResult['title'] = $wait['title']
                    $stepResult['observedIndex'] = $wait['observedIndex']
                    $stepResult['observedTotal'] = $wait['observedTotal']
                    $stepResult['elapsedMs'] = $wait['elapsedMs']
                }
                $steps += $stepResult
            }
        }
    } catch {
        $checkError = $_.Exception.Message
    } finally {
        if ($null -ne $proc) {
            $aliveAtEnd = Test-ProcessAlive -Process $proc
            if (-not $aliveAtEnd) { $exitCode = Get-ProcessExitCodeSafe -Process $proc }
            $terminatedByHarness = $aliveAtEnd
            [void](Stop-HarnessProcess -Process $proc)
            try { $proc.Dispose() } catch { }
        }
    }
    $result['steps'] = @($steps)
    $result['processAliveAtEnd'] = $aliveAtEnd
    $result['terminatedByHarness'] = $terminatedByHarness
    $result['exitCode'] = $exitCode
    if ($null -ne $proc -and -not $aliveAtEnd) { $result['exitedEarly'] = $true }
    $stdoutText = Read-SharedText -Path $stdoutPath
    $stderrText = Read-SharedText -Path $stderrPath
    $result['rawStdout'] = @(ConvertTo-NonEmptyLines -Text $stdoutText)
    $result['rawStderr'] = @(ConvertTo-NonEmptyLines -Text $stderrText)
    $panic = Test-PanicText -Text ($stderrText + [Environment]::NewLine + $stdoutText)
    $result['panicDetected'] = $panic
    if (-not [string]::IsNullOrWhiteSpace($checkError)) { $result['reason'] = 'navigation check error: ' + $checkError; return $result }
    if ($null -eq $startup -or $startup['status'] -ne 'pass') {
        $startupReason = 'startup title was not observed'
        if ($null -ne $startup -and $null -ne $startup['reason']) { $startupReason = [string]$startup['reason'] }
        $result['reason'] = 'startup check failed: ' + $startupReason
        return $result
    }
    $failedSteps = @($steps | Where-Object { $_['status'] -ne 'pass' })
    if ($failedSteps.Count -gt 0) {
        $reasons = @()
        foreach ($fs in $failedSteps) { $reasons += ('{0}: {1}' -f [string]$fs['stepName'], [string]$fs['reason']) }
        $result['reason'] = 'navigation step(s) failed: ' + ($reasons -join '; ')
        return $result
    }
    if (-not $aliveAtEnd) { $result['reason'] = ('process exited before navigation check completed (exit code {0})' -f [string]$exitCode); return $result }
    if ($panic) { $result['reason'] = 'panic marker detected in stderr/stdout'; return $result }
    $result['status'] = 'pass'
    $result['reason'] = $null
    return $result
}

function Test-PanicText {
    param([string]$Text)
    if ([string]::IsNullOrEmpty($Text)) { return $false }
    return $script:PanicRegex.IsMatch($Text)
}

function Get-ErrorDiagnostic {
    param([string]$StderrText, [string]$WindowTitle, [string]$ExpectedBaseName)
    $lines = @()
    $sources = @()
    foreach ($line in @(ConvertTo-NonEmptyLines -Text $StderrText)) {
        if ($line -match '^\[rv-(timing|zoom|pan)\]') { continue }
        if ($line -match '^rookieview:' -or $script:StderrErrorRegex.IsMatch($line)) { $lines += $line }
    }
    if ($lines.Count -gt 0) { $sources += 'stderr' }
    if (-not [string]::IsNullOrWhiteSpace($WindowTitle)) {
        $titleHasName = ($WindowTitle.IndexOf($ExpectedBaseName, [System.StringComparison]::OrdinalIgnoreCase) -ge 0)
        if ($titleHasName -or $script:TitleErrorRegex.IsMatch($WindowTitle)) { $sources += 'title' }
    }
    $observed = ($lines.Count -gt 0 -or ($sources -contains 'title'))
    $source = $null
    if ($sources.Count -gt 0) { $source = $sources -join '+' }
    return [ordered]@{ observed = $observed; source = $source; lines = @($lines) }
}

function Invoke-ErrorCase {
    param([string]$ExePath, [string]$CaseName, [string]$ArgumentPath, [string]$TempDir, [int]$TimeoutMs, [int]$SettleMs, [int]$PollMs)
    $result = [ordered]@{
        case = $CaseName; argumentPath = $ArgumentPath; argumentExistedAtStart = (Test-Path -LiteralPath $ArgumentPath -PathType Leaf)
        status = 'fail'; reason = $null; processId = $null; windowHandle = $null; windowTitle = $null
        windowCreated = $false; processAliveAfterSettle = $false; exitedBeforeWindow = $false; exitedDuringSettle = $false
        exitCode = $null; timedOutWaitingWindow = $false; terminatedByHarness = $false; panicDetected = $false
        diagnosticObserved = $false; diagnosticSource = $null; diagnosticLines = @(); rawStdout = @(); rawStderr = @(); durationMs = $null
    }
    if (-not (Test-Path -LiteralPath $ExePath -PathType Leaf)) { $result['reason'] = 'executable not found: ' + $ExePath; return $result }
    $stdoutPath = Join-Path $TempDir ('error-' + $CaseName + '.stdout.txt')
    $stderrPath = Join-Path $TempDir ('error-' + $CaseName + '.stderr.txt')
    $proc = $null
    $handle = [IntPtr]::Zero
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $runError = $null
    try {
        $proc = Start-RookieViewProcess -ExePath $ExePath -ArgumentPath $ArgumentPath -StdOutPath $stdoutPath -StdErrPath $stderrPath
        $result['processId'] = $proc.Id
        while ($true) {
            if (-not (Test-ProcessAlive -Process $proc)) {
                $result['exitedBeforeWindow'] = $true
                $result['exitCode'] = Get-ProcessExitCodeSafe -Process $proc
                break
            }
            $handle = Get-MainWindowHandleSafe -Process $proc
            if ($handle -ne [IntPtr]::Zero) {
                $result['windowCreated'] = $true
                $result['windowHandle'] = $handle.ToInt64()
                break
            }
            if ($sw.ElapsedMilliseconds -ge $TimeoutMs) { $result['timedOutWaitingWindow'] = $true; break }
            Start-Sleep -Milliseconds $PollMs
        }
        if ($result['windowCreated']) {
            $settleSw = [System.Diagnostics.Stopwatch]::StartNew()
            while ($settleSw.ElapsedMilliseconds -lt $SettleMs) {
                if (-not (Test-ProcessAlive -Process $proc)) {
                    $result['exitedDuringSettle'] = $true
                    $result['exitCode'] = Get-ProcessExitCodeSafe -Process $proc
                    break
                }
                Start-Sleep -Milliseconds $PollMs
            }
            $result['processAliveAfterSettle'] = Test-ProcessAlive -Process $proc
            if ($result['processAliveAfterSettle']) { $result['windowTitle'] = [RvQa.NativeMethods]::GetWindowTitle($handle) }
        }
    } catch {
        $runError = $_.Exception.Message
    } finally {
        if ($null -ne $proc) {
            $aliveBefore = Test-ProcessAlive -Process $proc
            if (-not $aliveBefore -and $null -eq $result['exitCode']) { $result['exitCode'] = Get-ProcessExitCodeSafe -Process $proc }
            $stopped = Stop-HarnessProcess -Process $proc
            $result['terminatedByHarness'] = $aliveBefore
            if (-not $stopped -and [string]::IsNullOrWhiteSpace([string]$result['reason'])) { $result['reason'] = 'failed to stop error-test process' }
            try { $proc.Dispose() } catch { }
        }
        $sw.Stop()
    }
    $stdoutText = Read-SharedText -Path $stdoutPath
    $stderrText = Read-SharedText -Path $stderrPath
    $result['rawStdout'] = @(ConvertTo-NonEmptyLines -Text $stdoutText)
    $result['rawStderr'] = @(ConvertTo-NonEmptyLines -Text $stderrText)
    $result['durationMs'] = [math]::Round($sw.Elapsed.TotalMilliseconds, 3)
    $result['panicDetected'] = Test-PanicText -Text ($stderrText + [Environment]::NewLine + $stdoutText)
    $baseName = [System.IO.Path]::GetFileName($ArgumentPath)
    $diag = Get-ErrorDiagnostic -StderrText $stderrText -WindowTitle ([string]$result['windowTitle']) -ExpectedBaseName $baseName
    $result['diagnosticObserved'] = [bool]$diag['observed']
    $result['diagnosticSource'] = $diag['source']
    $result['diagnosticLines'] = @($diag['lines'])
    if (-not [string]::IsNullOrWhiteSpace($runError)) { $result['reason'] = 'error protection run error: ' + $runError; return $result }
    if (-not [string]::IsNullOrWhiteSpace([string]$result['reason'])) { return $result }
    if ($result['exitedBeforeWindow']) { $result['reason'] = ('process exited before creating a window (exit code {0})' -f [string]$result['exitCode']) }
    elseif ($result['timedOutWaitingWindow']) { $result['reason'] = ('timed out after {0}ms waiting for a main window handle' -f $TimeoutMs) }
    elseif ($result['exitedDuringSettle']) { $result['reason'] = ('process exited during error-handling settle window (exit code {0})' -f [string]$result['exitCode']) }
    elseif ($result['panicDetected']) { $result['reason'] = 'panic marker detected in stderr/stdout' }
    elseif (-not $result['processAliveAfterSettle']) { $result['reason'] = 'process is not alive after error-handling settle window' }
    elseif (-not $result['diagnosticObserved']) { $result['reason'] = ('no readable error diagnostic observed (stderr has no error line; title="{0}")' -f [string]$result['windowTitle']) }
    else { $result['status'] = 'pass'; $result['reason'] = $null }
    return $result
}

function Invoke-ErrorProtectionCheck {
    param([string]$ExePath, [string]$BadDir, [string]$TempDir, [int]$TimeoutMs, [int]$SettleMs, [int]$PollMs)
    $result = [ordered]@{ status = 'fail'; reason = $null; casesPassed = 0; casesTotal = 2; missingFile = $null; corruptFile = $null }
    $missingDir = Join-Path $BadDir 'missing'
    $corruptDir = Join-Path $BadDir 'corrupt'
    $missingPath = Join-Path $missingDir 'missing.png'
    $corruptPath = Join-Path $corruptDir 'broken.png'
    try {
        if (-not (Test-Path -LiteralPath $missingDir)) { [void](New-Item -ItemType Directory -Path $missingDir -Force) }
        if (-not (Test-Path -LiteralPath $corruptDir)) { [void](New-Item -ItemType Directory -Path $corruptDir -Force) }
        [System.IO.File]::WriteAllBytes($corruptPath, [System.Text.Encoding]::ASCII.GetBytes('not a png'))
    } catch {
        $result['reason'] = 'failed to prepare error fixtures: ' + $_.Exception.Message
        return $result
    }
    $missing = Invoke-ErrorCase -ExePath $ExePath -CaseName 'missing' -ArgumentPath $missingPath -TempDir $TempDir -TimeoutMs $TimeoutMs -SettleMs $SettleMs -PollMs $PollMs
    $corrupt = Invoke-ErrorCase -ExePath $ExePath -CaseName 'corrupt' -ArgumentPath $corruptPath -TempDir $TempDir -TimeoutMs $TimeoutMs -SettleMs $SettleMs -PollMs $PollMs
    $result['missingFile'] = $missing
    $result['corruptFile'] = $corrupt
    $passed = 0
    if ($missing['status'] -eq 'pass') { $passed += 1 }
    if ($corrupt['status'] -eq 'pass') { $passed += 1 }
    $result['casesPassed'] = $passed
    if ($passed -eq 2) {
        $result['status'] = 'pass'
        $result['reason'] = $null
    } else {
        $reasons = @()
        if ($missing['status'] -ne 'pass') { $reasons += ('missing file: ' + [string]$missing['reason']) }
        if ($corrupt['status'] -ne 'pass') { $reasons += ('corrupt file: ' + [string]$corrupt['reason']) }
        $result['reason'] = $reasons -join '; '
    }
    return $result
}

function Remove-S3TempDirectory {
    param([string]$Path)
    if ([string]::IsNullOrWhiteSpace($Path) -or -not (Test-Path -LiteralPath $Path)) { return $true }
    $leaf = Split-Path -Leaf $Path
    if (-not $leaf.StartsWith('rookieview-s3-qa-', [System.StringComparison]::Ordinal)) { return $false }
    for ($attempt = 0; $attempt -lt 5; $attempt++) {
        try { Remove-Item -LiteralPath $Path -Recurse -Force -ErrorAction Stop } catch { }
        if (-not (Test-Path -LiteralPath $Path)) { return $true }
        Start-Sleep -Milliseconds 150
    }
    return (-not (Test-Path -LiteralPath $Path))
}

function Invoke-CleanupCheck {
    param([int[]]$PreexistingIds = @(), [string]$TempDir)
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
    $tempRemoved = Remove-S3TempDirectory -Path $TempDir
    $result = [ordered]@{
        status = 'pass'; reason = $null; trackedProcessIds = @($script:TrackedProcessIds)
        preexistingRookieviewProcessIds = @($PreexistingIds); residualRookieviewProcessIds = @($residualIds)
        residualTrackedProcessIds = @($trackedAlive); tempDirectory = $TempDir; tempDirectoryRemoved = $tempRemoved
    }
    $parts = @()
    if ($trackedAlive.Count -gt 0) { $parts += ('harness-started pid(s) still running: ' + ($trackedAlive -join ',')) }
    $other = @($residualIds | Where-Object { $trackedAlive -notcontains $_ })
    if ($other.Count -gt 0) { $parts += ('other rookieview pid(s) still running: ' + ($other -join ',')) }
    if (-not $tempRemoved) { $parts += ('temporary directory could not be removed: ' + $TempDir) }
    if ($parts.Count -gt 0) { $result['status'] = 'fail'; $result['reason'] = $parts -join '; ' }
    return $result
}

function Test-ImageSignature {
    param([string]$Path, [string]$Format)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $false }
    try { $bytes = [System.IO.File]::ReadAllBytes($Path) } catch { return $false }
    if ($bytes.Length -lt 4) { return $false }
    $fmt = $Format.ToLowerInvariant()
    if ($fmt -eq 'png') { return ($bytes.Length -ge 8 -and $bytes[0] -eq 0x89 -and $bytes[1] -eq 0x50 -and $bytes[2] -eq 0x4E -and $bytes[3] -eq 0x47 -and $bytes[4] -eq 0x0D -and $bytes[5] -eq 0x0A -and $bytes[6] -eq 0x1A -and $bytes[7] -eq 0x0A) }
    if ($fmt -eq 'jpg' -or $fmt -eq 'jpeg') { return ($bytes[0] -eq 0xFF -and $bytes[1] -eq 0xD8) }
    if ($fmt -eq 'bmp') { return ($bytes[0] -eq 0x42 -and $bytes[1] -eq 0x4D) }
    if ($fmt -eq 'webp') { return ($bytes.Length -ge 12 -and $bytes[0] -eq 0x52 -and $bytes[1] -eq 0x49 -and $bytes[2] -eq 0x46 -and $bytes[3] -eq 0x46 -and $bytes[8] -eq 0x57 -and $bytes[9] -eq 0x45 -and $bytes[10] -eq 0x42 -and $bytes[11] -eq 0x50) }
    if ($fmt -eq 'gif') { return ($bytes[0] -eq 0x47 -and $bytes[1] -eq 0x49 -and $bytes[2] -eq 0x46) }
    return $false
}

function Get-FixturePlan {
    param([string]$GoodDir)
    $allSourcesExist = $true
    foreach ($item in $script:MixedFixturePlan) {
        $src = Join-Path $GoodDir (([string]$item['Source']).Replace('/', '\'))
        if (-not (Test-Path -LiteralPath $src -PathType Leaf)) { $allSourcesExist = $false; break }
    }
    $entries = @()
    if ($allSourcesExist) {
        foreach ($item in $script:MixedFixturePlan) {
            $entries += [ordered]@{ name = [string]$item['Name']; format = [string]$item['Format']; source = (Join-Path $GoodDir (([string]$item['Source']).Replace('/', '\'))); generated = $false }
        }
        return [ordered]@{ mode = 'copied-mixed'; sourceDirectory = $GoodDir; entries = @($entries) }
    }
    for ($n = 1; $n -le $script:TotalImages; $n++) {
        $entries += [ordered]@{ name = ('img{0}.png' -f $n); format = 'png'; source = $null; generated = $true }
    }
    return [ordered]@{ mode = 'embedded-png'; sourceDirectory = $GoodDir; entries = @($entries) }
}

function New-S3Fixtures {
    param([string]$ImagesDir, $PlanResult)
    $entries = @($PlanResult['entries'])
    $expectedOrder = @($entries | ForEach-Object { [string]$_['name'] })
    $result = [ordered]@{
        status = 'fail'; reason = $null; mode = [string]$PlanResult['mode']; sourceDirectory = [string]$PlanResult['sourceDirectory']
        imagesDirectory = $ImagesDir; totalExpected = $script:TotalImages; totalCreated = 0
        expectedOrder = @($expectedOrder); creationOrder = @($script:CreationOrder); files = @()
    }
    try {
        if (-not (Test-Path -LiteralPath $ImagesDir)) { [void](New-Item -ItemType Directory -Path $ImagesDir -Force) }
    } catch {
        $result['reason'] = 'failed to create images directory: ' + $_.Exception.Message
        return $result
    }
    $files = @()
    $failures = @()
    foreach ($oneBased in $script:CreationOrder) {
        $entry = $entries[$oneBased - 1]
        $name = [string]$entry['name']
        $dst = Join-Path $ImagesDir $name
        $createError = $null
        try {
            if ($entry['generated']) {
                [System.IO.File]::WriteAllBytes($dst, $script:EmbeddedPngBytes)
            } else {
                Copy-Item -LiteralPath ([string]$entry['source']) -Destination $dst -Force -ErrorAction Stop
            }
        } catch {
            $createError = $_.Exception.Message
        }
        $exists = Test-Path -LiteralPath $dst -PathType Leaf
        $len = 0
        if ($exists) { try { $len = [int64](Get-Item -LiteralPath $dst).Length } catch { $len = 0 } }
        $sig = $false
        if ($exists -and $len -gt 0) { $sig = Test-ImageSignature -Path $dst -Format ([string]$entry['format']) }
        $files += [ordered]@{ index = [int]$oneBased; name = $name; format = [string]$entry['format']; source = $entry['source']; generated = [bool]$entry['generated']; bytes = $len; signatureOk = $sig }
        if ($null -ne $createError) { $failures += ('{0}: {1}' -f $name, $createError) }
        elseif (-not $exists -or $len -le 0) { $failures += ('{0}: missing or empty after fixture creation' -f $name) }
        elseif (-not $sig) { $failures += ('{0}: image signature check failed' -f $name) }
    }
    $result['files'] = @($files)
    $result['totalCreated'] = @($files | Where-Object { $_['bytes'] -gt 0 -and $_['signatureOk'] }).Count
    if ($failures.Count -eq 0 -and $result['totalCreated'] -eq $script:TotalImages) {
        $result['status'] = 'pass'
        $result['reason'] = $null
    } else {
        $result['reason'] = $failures -join '; '
    }
    return $result
}

function Get-KeyBindingsForJson {
    $out = [ordered]@{}
    foreach ($name in $script:KeyBindings.Keys) {
        $spec = $script:KeyBindings[$name]
        $out[[string]$name] = [ordered]@{ label = [string]$spec['Label']; virtualKey = ('0x{0:X2}' -f [int]$spec['VirtualKey']); scanCode = ('0x{0:X2}' -f [int]$spec['ScanCode']); extended = [bool]$spec['Extended'] }
    }
    return $out
}

# --- user32 keyboard/window interop ---
Initialize-QaNativeMethods

# --- resolve inputs and output ---
$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$script:TrackedProcessIds = New-Object System.Collections.ArrayList
$ExePath = Resolve-RepoPath -Path $Exe -BaseDir $RepoRoot
$OutPath = Resolve-RepoPath -Path $OutFile -BaseDir $RepoRoot
$exeExists = Test-Path -LiteralPath $ExePath -PathType Leaf
$exeBytes = $null
if ($exeExists) { try { $exeBytes = [int64](Get-Item -LiteralPath $ExePath).Length } catch { } }

$hostInfo = Get-QaHostInfo

$preexistingProcesses = @(Get-RookieviewProcesses)
$preexistingIds = @($preexistingProcesses | ForEach-Object { $_.Id })
$tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ('rookieview-s3-qa-' + [Guid]::NewGuid().ToString('N'))
[void](New-Item -ItemType Directory -Path $tempDir -Force)
$imagesDir = Join-Path $tempDir 'images'
$badDir = Join-Path $tempDir 'bad'

$fixturesResult = [ordered]@{ status = 'fail'; reason = 'fixtures check did not run'; mode = $null; sourceDirectory = $null; imagesDirectory = $imagesDir; totalExpected = $script:TotalImages; totalCreated = 0; expectedOrder = @(); creationOrder = @($script:CreationOrder); files = @() }
$navigationResult = [ordered]@{ status = 'fail'; reason = 'navigation check did not run'; fixtureMode = $null; imagesDirectory = $imagesDir; startFile = $null; total = $script:TotalImages; expectedOrder = @(); startup = $null; focus = $null; windowHandle = $null; processId = $null; steps = @(); processAliveAtEnd = $false; exitedEarly = $false; exitCode = $null; terminatedByHarness = $false; panicDetected = $false; rawStdout = @(); rawStderr = @() }
$errorResult = [ordered]@{ status = 'fail'; reason = 'error protection check did not run'; casesPassed = 0; casesTotal = 2; missingFile = $null; corruptFile = $null }
$cleanupResult = [ordered]@{ status = 'fail'; reason = 'cleanup check did not run'; trackedProcessIds = @(); preexistingRookieviewProcessIds = @($preexistingIds); residualRookieviewProcessIds = @(); residualTrackedProcessIds = @(); tempDirectory = $tempDir; tempDirectoryRemoved = $false }
$plan = $null
$jsonWriteError = $false
$overallPass = $false
$overallStatus = 'fail'
$checksPassed = 0
$overallExit = 1

try {
    try {
        $goodDir = Join-Path $RepoRoot 'crates\rv-image\tests\fixtures\good'
        $plan = Get-FixturePlan -GoodDir $goodDir
        $fixturesResult = New-S3Fixtures -ImagesDir $imagesDir -PlanResult $plan
    } catch {
        $fixturesResult['status'] = 'fail'
        $fixturesResult['reason'] = 'fixture setup error: ' + $_.Exception.Message
    }
    try {
        $navigationResult = Invoke-NavigationCheck -ExePath $ExePath -ImagesDir $imagesDir -PlanResult $plan -TempDir $tempDir -TimeoutMs $TimeoutMs -StepTimeoutMs $StepTimeoutMs -PollMs $PollMs
    } catch {
        $navigationResult['status'] = 'fail'
        $navigationResult['reason'] = 'navigation check error: ' + $_.Exception.Message
    }
    try {
        $errorResult = Invoke-ErrorProtectionCheck -ExePath $ExePath -BadDir $badDir -TempDir $tempDir -TimeoutMs $TimeoutMs -SettleMs $ErrorSettleMs -PollMs $PollMs
    } catch {
        $errorResult['status'] = 'fail'
        $errorResult['reason'] = 'error protection check error: ' + $_.Exception.Message
    }
    try {
        $cleanupResult = Invoke-CleanupCheck -PreexistingIds ([int[]]@($preexistingIds)) -TempDir $tempDir
    } catch {
        $cleanupResult['status'] = 'fail'
        $cleanupResult['reason'] = 'cleanup check error: ' + $_.Exception.Message
        [void](Remove-S3TempDirectory -Path $tempDir)
    }
    $statuses = @($fixturesResult['status'], $navigationResult['status'], $errorResult['status'], $cleanupResult['status'])
    $checksPassed = @($statuses | Where-Object { $_ -eq 'pass' }).Count
    $overallPass = ($checksPassed -eq 4)
    if ($overallPass) { $overallStatus = 'pass'; $overallExit = 0 }

    $parameters = [ordered]@{
        exe = $ExePath; exeExists = $exeExists; exeBytes = $exeBytes; outFile = $OutPath
        timeoutMs = $TimeoutMs; stepTimeoutMs = $StepTimeoutMs; errorSettleMs = $ErrorSettleMs; pollMs = $PollMs
        totalImages = $script:TotalImages; startFile = $script:StartFileName; startIndex = $script:StartIndex
        tempDirectory = $tempDir; fixtureMode = $fixturesResult['mode']; expectedOrder = @($fixturesResult['expectedOrder'])
        keyBindings = Get-KeyBindingsForJson
        navigationSequence = @($script:NavigationSequence | ForEach-Object { [ordered]@{ stepName = [string]$_['StepName']; action = [string]$_['Action']; expectedIndex = [int]$_['ExpectedIndex']; description = [string]$_['Description'] } })
    }
    $result = [ordered]@{
        schema = 'rookieview-s3-acceptance/v1'
        generatedAtUtc = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
        host = $hostInfo
        parameters = $parameters
        overall = [ordered]@{ status = $overallStatus; exitCode = $overallExit; checksTotal = 4; checksPassed = $checksPassed }
        checks = [ordered]@{ fixtures = $fixturesResult; navigation = $navigationResult; errorProtection = $errorResult; cleanup = $cleanupResult }
        notes = @(
            'Navigation passes only when the top-level title contains the exact expected filename and the expected [i/12] index for startup and every mapped key step.',
            'Key bindings are centralized in $script:KeyBindings; defaults are End/Home/Right/Left/PageDown/PageUp and are sent with user32 keybd_event after forcing foreground and clicking the client center.',
            'Natural sort expectation is img1..img12 by numeric filename segments; fixture files are created in a deliberately non-natural order.',
            'Error protection passes only when missing and corrupt startup paths create a window, stay alive through the settle window, emit no panic marker, and expose a readable diagnostic in stderr or the window title.',
            'Cleanup passes only when tracked PIDs exit, no rookieview-named process remains, and the temporary fixture directory is removed; pre-existing rookieview processes are never killed and make cleanup fail.'
        )
    }
    try {
        $outDir = Split-Path -Parent $OutPath
        if (-not (Test-Path -LiteralPath $outDir)) { [void](New-Item -ItemType Directory -Path $outDir -Force) }
        $json = $result | ConvertTo-Json -Depth 16
        $utf8NoBom = [System.Text.UTF8Encoding]::new($false)
        [System.IO.File]::WriteAllText($OutPath, $json + [Environment]::NewLine, $utf8NoBom)
    } catch {
        $jsonWriteError = $true
        Write-Output ('ERROR: failed to write JSON: ' + $_.Exception.Message)
    }

    Write-Output ''
    Write-Output '=== RookieView S3 acceptance ==='
    Write-Output ('exe        : {0} (exists={1})' -f $ExePath, [string]$exeExists)
    $fxStatus = ([string]$fixturesResult['status']).ToUpperInvariant()
    Write-Output ('[fixtures] {0} - mode={1}, created={2}/{3}, dir={4}' -f $fxStatus, [string]$fixturesResult['mode'], [string]$fixturesResult['totalCreated'], $script:TotalImages, [string]$fixturesResult['imagesDirectory'])
    if ($fixturesResult['status'] -ne 'pass') { Write-Output ('  reason: ' + [string]$fixturesResult['reason']) }

    $navStatus = ([string]$navigationResult['status']).ToUpperInvariant()
    Write-Output ('[navigation] {0} - expected order: {1}' -f $navStatus, (@($navigationResult['expectedOrder']) -join ', '))
    if ($null -ne $navigationResult['startup']) {
        $startup = $navigationResult['startup']
        $startupStatus = ([string]$startup['status']).ToUpperInvariant()
        Write-Output ('  [startup] {0} - expected "{1}" [{2}/{3}], observed="{4}"' -f $startupStatus, $script:StartFileName, $script:StartIndex, $script:TotalImages, [string]$startup['title'])
        if ($startup['status'] -ne 'pass') { Write-Output ('    reason: ' + [string]$startup['reason']) }
    }
    foreach ($step in @($navigationResult['steps'])) {
        $stepStatus = ([string]$step['status']).ToUpperInvariant()
        Write-Output ('  [{0}] {1}: key={2} expected={3} [{4}/{5}] observed="{6}"' -f $stepStatus, [string]$step['stepName'], [string]$step['key'], [string]$step['expectedFile'], [string]$step['expectedIndex'], $script:TotalImages, [string]$step['title'])
        if ($step['status'] -ne 'pass') { Write-Output ('    reason: ' + [string]$step['reason']) }
    }
    if ($navigationResult['status'] -ne 'pass') { Write-Output ('  reason: ' + [string]$navigationResult['reason']) }

    $errStatus = ([string]$errorResult['status']).ToUpperInvariant()
    Write-Output ('[errorProtection] {0} - cases={1}/{2}' -f $errStatus, [string]$errorResult['casesPassed'], [string]$errorResult['casesTotal'])
    foreach ($caseName in @('missingFile', 'corruptFile')) {
        $case = $errorResult[$caseName]
        if ($null -eq $case) { continue }
        $caseStatus = ([string]$case['status']).ToUpperInvariant()
        Write-Output ('  [{0}] {1}: path={2}, aliveAfterSettle={3}, diagnostic={4}, title="{5}"' -f $caseStatus, [string]$case['case'], [string]$case['argumentPath'], [string]$case['processAliveAfterSettle'], [string]$case['diagnosticObserved'], [string]$case['windowTitle'])
        if ($case['status'] -ne 'pass') { Write-Output ('    reason: ' + [string]$case['reason']) }
    }
    if ($errorResult['status'] -ne 'pass') { Write-Output ('  reason: ' + [string]$errorResult['reason']) }

    $cleanupStatus = ([string]$cleanupResult['status']).ToUpperInvariant()
    Write-Output ('[cleanup] {0} - trackedPids=[{1}], residualRookieviewPids=[{2}], tempDirRemoved={3}' -f $cleanupStatus, (@($cleanupResult['trackedProcessIds']) -join ', '), (@($cleanupResult['residualRookieviewProcessIds']) -join ', '), [string]$cleanupResult['tempDirectoryRemoved'])
    if ($cleanupResult['status'] -ne 'pass') { Write-Output ('  reason: ' + [string]$cleanupResult['reason']) }

    Write-Output ('OVERALL: {0} ({1}/4 checks passed)' -f $overallStatus.ToUpperInvariant(), $checksPassed)
    if (-not $jsonWriteError) { Write-Output ('Wrote JSON: ' + $OutPath) }
} finally {
    if (Test-Path -LiteralPath $tempDir) { [void](Remove-S3TempDirectory -Path $tempDir) }
}

if ($jsonWriteError) { exit 2 }
if ($overallPass) { exit 0 }
exit 1
