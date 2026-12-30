#requires -Version 5.1
<#
.SYNOPSIS
    RookieView v0.1.1 shell registration QA: install, verify associations and cascading menus,
    uninstall, confirm cleanup and untouched defaults/user data, and verify portable zero writes.
.DESCRIPTION
    Repeatable local acceptance harness for the Inno Setup shell integration slice (E-4).
    This script never builds anything and never edits source files. It installs the supplied
    setup silently into a unique temporary directory (Per-User, no UAC), inspects the real
    HKCU registry, uninstalls with unins000.exe, and checks that every RookieView value/key is
    removed while extension defaults and user data remain intact. Finally it runs the portable
    rookieview-cli.exe --version with before/after registry absence checks.
    Exit codes: 0 = PASS (all checks), 1 = FAIL (one or more checks or harness error).
    ASCII-only source so Windows PowerShell 5.1 and PowerShell 7 parse it identically.
#>
[CmdletBinding()]
param(
    [string]$SetupPath = 'dist\RookieView-v0.2.3-win-x64-setup.exe',
    [string]$CliExe = 'target/release/rookieview-cli.exe',
    [string]$OutFile = 'scripts/qa/out/v011-shell-registration.json',
    [ValidateRange(5000, 600000)][int]$TimeoutMs = 120000
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'common.ps1')

$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$script:Hkcr = [Microsoft.Win32.Registry]::ClassesRoot
$script:Hkcu = [Microsoft.Win32.Registry]::CurrentUser
$script:Checks = New-Object System.Collections.ArrayList

$Formats = @(
    [pscustomobject]@{ Fmt = 'png';  ProgId = 'RookieView.Image.png';  Description = 'RookieView PNG image';  Extensions = @('.png') }
    [pscustomobject]@{ Fmt = 'jpeg'; ProgId = 'RookieView.Image.jpeg'; Description = 'RookieView JPEG image'; Extensions = @('.jpg', '.jpeg', '.jfif') }
    [pscustomobject]@{ Fmt = 'bmp';  ProgId = 'RookieView.Image.bmp';  Description = 'RookieView BMP image';  Extensions = @('.bmp') }
    [pscustomobject]@{ Fmt = 'webp'; ProgId = 'RookieView.Image.webp'; Description = 'RookieView WebP image'; Extensions = @('.webp') }
    [pscustomobject]@{ Fmt = 'gif';  ProgId = 'RookieView.Image.gif';  Description = 'RookieView GIF image';  Extensions = @('.gif') }
    [pscustomobject]@{ Fmt = 'tiff'; ProgId = 'RookieView.Image.tiff'; Description = 'RookieView TIFF image'; Extensions = @('.tif', '.tiff') }
    [pscustomobject]@{ Fmt = 'ico';  ProgId = 'RookieView.Image.ico';  Description = 'RookieView ICO image';  Extensions = @('.ico') }
    [pscustomobject]@{ Fmt = 'tga';  ProgId = 'RookieView.Image.tga';  Description = 'RookieView TGA image';  Extensions = @('.tga') }
    [pscustomobject]@{ Fmt = 'qoi';  ProgId = 'RookieView.Image.qoi';  Description = 'RookieView QOI image';  Extensions = @('.qoi') }
    [pscustomobject]@{ Fmt = 'pnm';  ProgId = 'RookieView.Image.pnm';  Description = 'RookieView PNM image';  Extensions = @('.pbm', '.pgm', '.ppm', '.pnm') }
    [pscustomobject]@{ Fmt = 'hdr';  ProgId = 'RookieView.Image.hdr';  Description = 'RookieView HDR image';  Extensions = @('.hdr') }
    [pscustomobject]@{ Fmt = 'exr';  ProgId = 'RookieView.Image.exr';  Description = 'RookieView EXR image';  Extensions = @('.exr') }
    [pscustomobject]@{ Fmt = 'dds';  ProgId = 'RookieView.Image.dds';  Description = 'RookieView DDS image';  Extensions = @('.dds') }
    [pscustomobject]@{ Fmt = 'jxl';  ProgId = 'RookieView.Image.jxl';  Description = 'RookieView JXL image';  Extensions = @('.jxl') }
    [pscustomobject]@{ Fmt = 'psd';  ProgId = 'RookieView.Image.psd';  Description = 'RookieView PSD image';  Extensions = @('.psd') }
    [pscustomobject]@{ Fmt = 'svg';  ProgId = 'RookieView.Image.svg';  Description = 'RookieView SVG image';  Extensions = @('.svg') }
    [pscustomobject]@{ Fmt = 'jp2';  ProgId = 'RookieView.Image.jp2';  Description = 'RookieView JPEG 2000 image';  Extensions = @('.jp2', '.j2k', '.j2c') }
    [pscustomobject]@{ Fmt = 'pcx';  ProgId = 'RookieView.Image.pcx';  Description = 'RookieView PCX image';  Extensions = @('.pcx') }
    [pscustomobject]@{ Fmt = 'avif'; ProgId = 'RookieView.Image.avif'; Description = 'RookieView AVIF image'; Extensions = @('.avif', '.avifs') }
    [pscustomobject]@{ Fmt = 'raw';  ProgId = 'RookieView.Image.raw';  Description = 'RookieView Camera RAW image'; Extensions = @('.dng', '.cr2', '.cr3', '.nef', '.nrw', '.arw', '.srf', '.sr2', '.orf', '.rw2', '.raf', '.pef', '.srw', '.3fr', '.erf', '.kdc', '.dcr', '.mrw', '.x3f') }
    [pscustomobject]@{ Fmt = 'zip';  ProgId = 'RookieView.Archive.zip'; Description = 'RookieView ZIP archive'; Extensions = @('.zip', '.cbz') }
    [pscustomobject]@{ Fmt = '7z';   ProgId = 'RookieView.Archive.7z';  Description = 'RookieView 7Z archive';  Extensions = @('.7z', '.cb7') }
    [pscustomobject]@{ Fmt = 'tar';  ProgId = 'RookieView.Archive.tar'; Description = 'RookieView TAR archive'; Extensions = @('.tar', '.tgz') }
)
$ExcludedExtensions = @('.heic', '.heif', '.psb', '.clip', '.rar', '.cbr', '.gz')
$Aliases = New-Object System.Collections.Generic.List[object]
foreach ($fmt in $Formats) {
    foreach ($ext in $fmt.Extensions) {
        [void]$Aliases.Add([pscustomobject]@{ Ext = $ext; Fmt = $fmt.Fmt; ProgId = $fmt.ProgId; Description = $fmt.Description })
    }
}

$AppDescEnglish = 'RookieView image viewer'
$AppDescChinese = [System.Text.RegularExpressions.Regex]::Unescape('RookieView \u56fe\u50cf\u67e5\u770b\u5668')
$OpenLabelEnglish = 'Open with RookieView'
$OpenLabelChinese = [System.Text.RegularExpressions.Regex]::Unescape('\u7528 RookieView \u6253\u5f00')
$BrowseLabelEnglish = 'Browse folder in RookieView'
$BrowseLabelChinese = [System.Text.RegularExpressions.Regex]::Unescape('\u7528 RookieView \u6d4f\u89c8\u6587\u4ef6\u5939')
$SlideshowLabelEnglish = 'Start slideshow in RookieView'
$SlideshowLabelChinese = [System.Text.RegularExpressions.Regex]::Unescape('\u7528 RookieView \u5e7b\u706f\u7247\u64ad\u653e')

function Get-RegValueInfo {
    param(
        [Microsoft.Win32.RegistryKey]$Root,
        [string]$SubKey,
        [string]$ValueName = ''
    )
    $key = $null
    try {
        $key = $Root.OpenSubKey($SubKey, $false)
        if ($null -eq $key) {
            return [pscustomobject]@{ keyExists = $false; valueExists = $false; value = $null; valueKind = '' }
        }
        $names = @($key.GetValueNames())
        $matchName = $null
        foreach ($n in $names) {
            if ($n -ieq $ValueName) { $matchName = $n; break }
        }
        if ($null -eq $matchName) {
            return [pscustomobject]@{ keyExists = $true; valueExists = $false; value = $null; valueKind = '' }
        }
        $val = $key.GetValue($matchName, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        $kind = ''
        try { $kind = $key.GetValueKind($matchName).ToString() } catch { $kind = '' }
        return [pscustomobject]@{ keyExists = $true; valueExists = $true; value = $val; valueKind = $kind }
    } finally {
        if ($null -ne $key) { $key.Dispose() }
    }
}

function Test-RegKeyExists {
    param([Microsoft.Win32.RegistryKey]$Root, [string]$SubKey)
    $key = $null
    try {
        $key = $Root.OpenSubKey($SubKey, $false)
        return ($null -ne $key)
    } finally {
        if ($null -ne $key) { $key.Dispose() }
    }
}

function Get-RegValueNames {
    param([Microsoft.Win32.RegistryKey]$Root, [string]$SubKey)
    $key = $null
    try {
        $key = $Root.OpenSubKey($SubKey, $false)
        if ($null -eq $key) { return @() }
        return $key.GetValueNames()
    } finally {
        if ($null -ne $key) { $key.Dispose() }
    }
}

function Get-DefaultValueSnapshot {
    param([Microsoft.Win32.RegistryKey]$Root, [string]$SubKey)
    $info = Get-RegValueInfo -Root $Root -SubKey $SubKey -ValueName ''
    $val = $null
    if ($info.valueExists) { $val = [string]$info.value }
    return [ordered]@{
        keyExists = [bool]$info.keyExists
        valueExists = [bool]$info.valueExists
        value = $val
        valueKind = [string]$info.valueKind
    }
}

function Test-DefaultValueEqual {
    param($Before, $After)
    if ([bool]$Before['valueExists'] -ne [bool]$After['valueExists']) { return $false }
    if (-not [bool]$Before['valueExists']) { return $true }
    return (([string]$Before['value'] -ceq [string]$After['value']) -and ([string]$Before['valueKind'] -eq [string]$After['valueKind']))
}

function Test-NameSetContainsAll {
    param([string[]]$Actual, [string[]]$Expected)
    foreach ($exp in @($Expected)) {
        $found = $false
        foreach ($act in @($Actual)) {
            if ($act -ieq $exp) { $found = $true; break }
        }
        if (-not $found) { return $false }
    }
    return $true
}

function Add-Check {
    param([string]$Id, [bool]$Pass, [string]$Detail)
    [void]$script:Checks.Add([ordered]@{ id = $Id; pass = $Pass; detail = $Detail })
}

function Add-Failure {
    param([System.Collections.Generic.List[string]]$Failures, [string]$Message)
    [void]$Failures.Add($Message)
}

function Complete-Check {
    param([string]$Id, [System.Collections.Generic.List[string]]$Failures, [string]$PassDetail)
    if ($Failures.Count -eq 0) {
        Add-Check -Id $Id -Pass $true -Detail $PassDetail
    } else {
        $detail = (@($Failures) -join '; ')
        if ($detail.Length -gt 3000) { $detail = $detail.Substring(0, 3000) + '...' }
        Add-Check -Id $Id -Pass $false -Detail $detail
    }
}

function Test-StringValue {
    param(
        [System.Collections.Generic.List[string]]$Failures,
        [Microsoft.Win32.RegistryKey]$Root,
        [string]$SubKey,
        [string]$ValueName,
        [string[]]$ExpectedAny,
        [string]$Label,
        [switch]$CaseInsensitive
    )
    $info = Get-RegValueInfo -Root $Root -SubKey $SubKey -ValueName $ValueName
    $valueDisplay = '(default)'
    if ($ValueName -ne '') { $valueDisplay = $ValueName }
    if (-not $info.keyExists) {
        Add-Failure -Failures $Failures -Message ($Label + ': missing key ' + $SubKey)
        return
    }
    if (-not $info.valueExists) {
        Add-Failure -Failures $Failures -Message ($Label + ': missing value ' + $SubKey + ' [' + $valueDisplay + ']')
        return
    }
    $actual = [string]$info.value
    $matched = $false
    foreach ($exp in @($ExpectedAny)) {
        if ($CaseInsensitive) {
            if ($actual -ieq [string]$exp) { $matched = $true; break }
        } else {
            if ($actual -ceq [string]$exp) { $matched = $true; break }
        }
    }
    if (-not $matched) {
        Add-Failure -Failures $Failures -Message ($Label + ': value mismatch at ' + $SubKey + ' [' + $valueDisplay + ']: expected [' + (@($ExpectedAny) -join ' | ') + '] got [' + $actual + ']')
    }
}

function Test-EmptyStringValue {
    param(
        [System.Collections.Generic.List[string]]$Failures,
        [Microsoft.Win32.RegistryKey]$Root,
        [string]$SubKey,
        [string]$ValueName,
        [string]$Label
    )
    $info = Get-RegValueInfo -Root $Root -SubKey $SubKey -ValueName $ValueName
    if (-not $info.keyExists) {
        Add-Failure -Failures $Failures -Message ($Label + ': missing key ' + $SubKey)
        return
    }
    if (-not $info.valueExists) {
        Add-Failure -Failures $Failures -Message ($Label + ': missing value ' + $SubKey + ' [' + $ValueName + ']')
        return
    }
    $actual = ''
    if ($null -ne $info.value) { $actual = [string]$info.value }
    if ($actual.Length -ne 0) {
        Add-Failure -Failures $Failures -Message ($Label + ': expected empty data at ' + $SubKey + ' [' + $ValueName + '] got [' + $actual + ']')
    }
}

function Test-KeyAbsent {
    param(
        [System.Collections.Generic.List[string]]$Failures,
        [Microsoft.Win32.RegistryKey]$Root,
        [string]$SubKey,
        [string]$Label
    )
    if (Test-RegKeyExists -Root $Root -SubKey $SubKey) {
        Add-Failure -Failures $Failures -Message ($Label + ': key still exists ' + $SubKey)
    }
}

function Test-ValueAbsent {
    param(
        [System.Collections.Generic.List[string]]$Failures,
        [Microsoft.Win32.RegistryKey]$Root,
        [string]$SubKey,
        [string]$ValueName,
        [string]$Label
    )
    $info = Get-RegValueInfo -Root $Root -SubKey $SubKey -ValueName $ValueName
    if ($info.valueExists) {
        Add-Failure -Failures $Failures -Message ($Label + ': value still exists ' + $SubKey + ' [' + $ValueName + ']')
    }
}

function New-UserDataSentinel {
    param([string]$Directory)
    $dirExisted = Test-Path -LiteralPath $Directory -PathType Container
    $createdDir = $false
    if (-not $dirExisted) {
        if (Test-Path -LiteralPath $Directory) { throw ('User data path exists but is not a directory: ' + $Directory) }
        [void](New-Item -ItemType Directory -Path $Directory -Force)
        $createdDir = $true
    }
    $file = Join-Path $Directory ('.v011-shell-qa-sentinel-' + [Guid]::NewGuid().ToString('N') + '.txt')
    $content = 'RookieView v0.1.1 shell registration QA sentinel'
    [System.IO.File]::WriteAllText($file, $content, [System.Text.UTF8Encoding]::new($false))
    return [pscustomobject]@{ Directory = $Directory; File = $file; Content = $content; CreatedDirectory = $createdDir }
}

function Test-UserDataSentinel {
    param($Sentinel)
    if ($null -eq $Sentinel) { return $false }
    if (-not (Test-Path -LiteralPath $Sentinel.File -PathType Leaf)) { return $false }
    try { return ((Read-SharedText -Path $Sentinel.File) -ceq $Sentinel.Content) } catch { return $false }
}

function Remove-UserDataSentinel {
    param($Sentinel)
    if ($null -eq $Sentinel) { return }
    try {
        if (Test-Path -LiteralPath $Sentinel.File -PathType Leaf) {
            Remove-Item -LiteralPath $Sentinel.File -Force -ErrorAction Stop
        }
    } catch { }
    if ($Sentinel.CreatedDirectory -and (Test-Path -LiteralPath $Sentinel.Directory -PathType Container)) {
        try {
            $remaining = @(Get-ChildItem -LiteralPath $Sentinel.Directory -Force -ErrorAction Stop)
            if ($remaining.Count -eq 0) { Remove-Item -LiteralPath $Sentinel.Directory -Force -ErrorAction Stop }
        } catch { }
    }
}

function Invoke-SilentProcess {
    param([string]$FilePath, [string]$Arguments, [int]$TimeoutMs)
    $proc = Start-Process -FilePath $FilePath -ArgumentList $Arguments -PassThru -WindowStyle Hidden -ErrorAction Stop
    $exited = $proc.WaitForExit($TimeoutMs)
    $timedOut = (-not $exited)
    if ($timedOut) { [void](Stop-HarnessProcess -Process $proc) }
    $code = $null
    try { if ($proc.HasExited) { $code = $proc.ExitCode } } catch { $code = $null }
    try { $proc.Dispose() } catch { }
    return [pscustomobject]@{ ExitCode = $code; TimedOut = $timedOut }
}

function Invoke-CliVersion {
    param([string]$FilePath, [int]$TimeoutMs)
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $FilePath
    $psi.Arguments = '--version'
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $psi.WorkingDirectory = Split-Path -Parent $FilePath
    $proc = New-Object System.Diagnostics.Process
    $proc.StartInfo = $psi
    [void]$proc.Start()
    $outTask = $proc.StandardOutput.ReadToEndAsync()
    $errTask = $proc.StandardError.ReadToEndAsync()
    $exited = $proc.WaitForExit($TimeoutMs)
    $timedOut = (-not $exited)
    if ($timedOut) {
        try { $proc.Kill() } catch { }
        try { [void]$proc.WaitForExit(5000) } catch { }
    }
    $stdout = ''
    $stderr = ''
    try { $stdout = [string]$outTask.Result } catch { $stdout = '' }
    try { $stderr = [string]$errTask.Result } catch { $stderr = '' }
    $code = $null
    try { if ($proc.HasExited) { $code = $proc.ExitCode } } catch { $code = $null }
    try { $proc.Dispose() } catch { }
    return [pscustomobject]@{ ExitCode = $code; TimedOut = $timedOut; StdOut = $stdout.Trim(); StdErr = $stderr.Trim() }
}

function Invoke-RegQueryExitCode {
    param([string]$KeyPath)
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = 'reg.exe'
    $queryArgs = 'query "' + $KeyPath + '"'
    if ([Environment]::Is64BitOperatingSystem) { $queryArgs = $queryArgs + ' /reg:64' }
    $psi.Arguments = $queryArgs
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $proc = New-Object System.Diagnostics.Process
    $proc.StartInfo = $psi
    [void]$proc.Start()
    [void]$proc.StandardOutput.ReadToEnd()
    [void]$proc.StandardError.ReadToEnd()
    $proc.WaitForExit()
    $code = $proc.ExitCode
    $proc.Dispose()
    return $code
}

function Get-ZeroWritePresence {
    return [ordered]@{
        softwareRookieView = (Test-RegKeyExists -Root $script:Hkcu -SubKey 'Software\RookieView')
        applicationsExe = (Test-RegKeyExists -Root $script:Hkcu -SubKey 'Software\Classes\Applications\rookieview.exe')
        legacyApplicationsExe = (Test-RegKeyExists -Root $script:Hkcu -SubKey 'Software\Applications\rookieview.exe')
    }
}

function Test-ZeroWritePresenceClean {
    param($Presence)
    return ((-not [bool]$Presence['softwareRookieView']) -and (-not [bool]$Presence['applicationsExe']) -and (-not [bool]$Presence['legacyApplicationsExe']))
}

$SetupFull = Resolve-RepoPath -Path $SetupPath -BaseDir $RepoRoot
$CliFull = Resolve-RepoPath -Path $CliExe -BaseDir $RepoRoot
$OutPath = Resolve-RepoPath -Path $OutFile -BaseDir $RepoRoot
$InstallDir = Join-Path ([System.IO.Path]::GetTempPath()) ('RookieView-v011-shell-qa-' + [Guid]::NewGuid().ToString('N'))
$ExpectedExe = Join-Path $InstallDir 'rookieview.exe'
$InstalledCliExe = Join-Path $InstallDir 'rookieview-cli.exe'
$InstalledCodecHostExe = Join-Path $InstallDir 'rv-codec-host.exe'
$InstalledLibRawDll = Join-Path $InstallDir 'raw_r.dll'
$UninsExe = Join-Path $InstallDir 'unins000.exe'
$ExpectedIcon = $ExpectedExe + ',0'
$ExpectedCommand = '"' + $ExpectedExe + '" "%1"'
$ExpectedSlideshowCommand = '"' + $ExpectedExe + '" --slideshow "%1"'

$OverallPass = $false
$FatalError = $null
$InstallAttempted = $false
$UninstallerRan = $false
$FallbackUninstallResult = $null
$InstallResult = $null
$UninstallResult = $null
$InstallFilesPresent = $false
$UninstallerPresent = $false
$PortableResult = $null
$RegEvidence = [ordered]@{}
$ResidualInfo = $null
$ObservedLabels = [ordered]@{}
$HkcrSnapshot = @()
$HkcuSnapshot = @()
$HkcrBefore = @{}
$HkcuBefore = @{}
$OpenWithBaseline = @()
$RegisteredBaseline = @()
$Sentinels = @()
$UninstallSettled = $false

try {
    $failures = New-Object System.Collections.Generic.List[string]
    if (-not (Test-Path -LiteralPath $SetupFull -PathType Leaf)) {
        Add-Failure -Failures $failures -Message ('Setup missing: ' + $SetupFull)
    }
    if (-not (Test-Path -LiteralPath $CliFull -PathType Leaf)) {
        Add-Failure -Failures $failures -Message ('Portable CLI missing: ' + $CliFull)
    }
    Complete-Check -Id 'prerequisites' -Failures $failures -PassDetail ('setup=[' + $SetupFull + '] cli=[' + $CliFull + ']')
    $canRun = ($failures.Count -eq 0)

    if ($canRun) {
        $failures = New-Object System.Collections.Generic.List[string]
        if (Test-RegKeyExists -Root $script:Hkcu -SubKey 'Software\RookieView') { Add-Failure -Failures $failures -Message 'pre-existing HKCU\Software\RookieView' }
        if (Test-RegKeyExists -Root $script:Hkcu -SubKey 'Software\Classes\Applications\rookieview.exe') { Add-Failure -Failures $failures -Message 'pre-existing HKCU\Software\Classes\Applications\rookieview.exe' }
        if (Test-RegKeyExists -Root $script:Hkcu -SubKey 'Software\Classes\Directory\shell\RookieView') { Add-Failure -Failures $failures -Message 'pre-existing Directory\shell\RookieView' }
        if ((Get-RegValueInfo -Root $script:Hkcu -SubKey 'Software\RegisteredApplications' -ValueName 'RookieView').valueExists) { Add-Failure -Failures $failures -Message 'pre-existing RegisteredApplications\RookieView value' }
        foreach ($fmt in $Formats) {
            if (Test-RegKeyExists -Root $script:Hkcu -SubKey ('Software\Classes\' + $fmt.ProgId)) { Add-Failure -Failures $failures -Message ('pre-existing ProgID ' + $fmt.ProgId) }
        }
        foreach ($alias in $Aliases) {
            $owSub = 'Software\Classes\' + $alias.Ext + '\OpenWithProgids'
            if ((Get-RegValueInfo -Root $script:Hkcu -SubKey $owSub -ValueName $alias.ProgId).valueExists) { Add-Failure -Failures $failures -Message ('pre-existing OpenWithProgids\' + $alias.ProgId + ' under ' + $alias.Ext) }
            $ctxSub = 'Software\Classes\SystemFileAssociations\' + $alias.Ext + '\shell\RookieView'
            if (Test-RegKeyExists -Root $script:Hkcu -SubKey $ctxSub) { Add-Failure -Failures $failures -Message ('pre-existing SystemFileAssociations ' + $alias.Ext + ' ctx menu') }
        }
        Complete-Check -Id 'precondition.clean' -Failures $failures -PassDetail 'no pre-existing RookieView registry registration'
        $canRun = ($failures.Count -eq 0)
    }

    if ($canRun) {
        $hkcrList = New-Object System.Collections.ArrayList
        $hkcuList = New-Object System.Collections.ArrayList
        foreach ($alias in $Aliases) {
            $snapCr = Get-DefaultValueSnapshot -Root $script:Hkcr -SubKey $alias.Ext
            $HkcrBefore[$alias.Ext] = $snapCr
            [void]$hkcrList.Add([ordered]@{
                ext = $alias.Ext
                keyExisted = [bool]$snapCr['keyExists']
                defaultValueExists = [bool]$snapCr['valueExists']
                defaultValue = $snapCr['value']
                defaultValueKind = $snapCr['valueKind']
            })
            $snapCu = Get-DefaultValueSnapshot -Root $script:Hkcu -SubKey ('Software\Classes\' + $alias.Ext)
            $HkcuBefore[$alias.Ext] = $snapCu
            [void]$hkcuList.Add([ordered]@{
                ext = $alias.Ext
                keyExisted = [bool]$snapCu['keyExists']
                defaultValueExists = [bool]$snapCu['valueExists']
                defaultValue = $snapCu['value']
                defaultValueKind = $snapCu['valueKind']
            })
        }
        $HkcrSnapshot = @($hkcrList)
        $HkcuSnapshot = @($hkcuList)

        $openWithList = New-Object System.Collections.ArrayList
        foreach ($alias in $Aliases) {
            $owSub = 'Software\Classes\' + $alias.Ext + '\OpenWithProgids'
            $names = @(Get-RegValueNames -Root $script:Hkcu -SubKey $owSub | Sort-Object)
            [void]$openWithList.Add([ordered]@{ ext = $alias.Ext; names = $names })
        }
        $OpenWithBaseline = @($openWithList)
        $RegisteredBaseline = @(Get-RegValueNames -Root $script:Hkcu -SubKey 'Software\RegisteredApplications' | Sort-Object)

        $Sentinels = @(
            (New-UserDataSentinel -Directory (Join-Path $env:APPDATA 'RookieView')),
            (New-UserDataSentinel -Directory (Join-Path $env:LOCALAPPDATA 'RookieView'))
        )

        $InstallAttempted = $true
        $installArgs = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DIR="' + $InstallDir + '"'
        $InstallResult = Invoke-SilentProcess -FilePath $SetupFull -Arguments $installArgs -TimeoutMs $TimeoutMs
        $failures = New-Object System.Collections.Generic.List[string]
        if ($InstallResult.TimedOut) { Add-Failure -Failures $failures -Message 'installer timed out' }
        if ($InstallResult.ExitCode -ne 0) { Add-Failure -Failures $failures -Message ('installer exit code=' + [string]$InstallResult.ExitCode) }
        Complete-Check -Id 'install.exit' -Failures $failures -PassDetail ('silent Per-User install exit=0 dir=' + $InstallDir)

        $failures = New-Object System.Collections.Generic.List[string]
        $InstallFilesPresent = $true
        foreach ($file in @($ExpectedExe, $InstalledCliExe, $InstalledCodecHostExe, $InstalledLibRawDll, (Join-Path $InstallDir 'unins000.exe'))) {
            if (-not (Test-Path -LiteralPath $file -PathType Leaf)) {
                $InstallFilesPresent = $false
                Add-Failure -Failures $failures -Message ('missing installed file ' + $file)
            }
        }
        if (Test-Path -LiteralPath (Join-Path $InstallDir 'portable.flag')) { Add-Failure -Failures $failures -Message 'installer must not create portable.flag' }
        $UninstallerPresent = Test-Path -LiteralPath $UninsExe -PathType Leaf
        Complete-Check -Id 'install.files' -Failures $failures -PassDetail 'rookieview.exe, rookieview-cli.exe, rv-codec-host.exe, raw_r.dll, and unins000.exe installed; no portable.flag'

        $failures = New-Object System.Collections.Generic.List[string]
        $appSub = 'Software\Classes\Applications\rookieview.exe'
        Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey $appSub -ValueName 'FriendlyAppName' -ExpectedAny @('RookieView') -Label 'Applications FriendlyAppName'
        Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey ($appSub + '\DefaultIcon') -ValueName '' -ExpectedAny @($ExpectedIcon) -Label 'Applications DefaultIcon' -CaseInsensitive
        Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey ($appSub + '\shell\open\command') -ValueName '' -ExpectedAny @($ExpectedCommand) -Label 'Applications open command' -CaseInsensitive
        foreach ($alias in $Aliases) {
            Test-EmptyStringValue -Failures $failures -Root $script:Hkcu -SubKey ($appSub + '\SupportedTypes') -ValueName $alias.Ext -Label ('SupportedTypes ' + $alias.Ext)
        }
        Complete-Check -Id 'assoc.applications' -Failures $failures -PassDetail ('Applications\rookieview.exe FriendlyAppName/DefaultIcon/command + ' + [string]$Aliases.Count + ' SupportedTypes aliases')

        $failures = New-Object System.Collections.Generic.List[string]
        foreach ($fmt in $Formats) {
            $progSub = 'Software\Classes\' + $fmt.ProgId
            Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey $progSub -ValueName '' -ExpectedAny @($fmt.Description) -Label ('ProgID ' + $fmt.Fmt + ' description')
            Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey ($progSub + '\DefaultIcon') -ValueName '' -ExpectedAny @($ExpectedIcon) -Label ('ProgID ' + $fmt.Fmt + ' DefaultIcon') -CaseInsensitive
            Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey ($progSub + '\shell\open\command') -ValueName '' -ExpectedAny @($ExpectedCommand) -Label ('ProgID ' + $fmt.Fmt + ' open command') -CaseInsensitive
        }
        Complete-Check -Id 'assoc.progids' -Failures $failures -PassDetail ([string]$Formats.Count + ' ProgIDs with friendly description, DefaultIcon, and open command')

        $failures = New-Object System.Collections.Generic.List[string]
        foreach ($alias in $Aliases) {
            $owSub = 'Software\Classes\' + $alias.Ext + '\OpenWithProgids'
            Test-EmptyStringValue -Failures $failures -Root $script:Hkcu -SubKey $owSub -ValueName $alias.ProgId -Label ('OpenWithProgids ' + $alias.Ext + ' -> ' + $alias.ProgId)
        }
        Complete-Check -Id 'assoc.openwithprogids' -Failures $failures -PassDetail ([string]$Aliases.Count + ' extension OpenWithProgids values point to the canonical ProgID with empty data')

        $failures = New-Object System.Collections.Generic.List[string]
        Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey 'Software\RegisteredApplications' -ValueName 'RookieView' -ExpectedAny @('Software\RookieView\Capabilities') -Label 'RegisteredApplications RookieView'
        Complete-Check -Id 'assoc.registeredapplications' -Failures $failures -PassDetail 'RegisteredApplications RookieView -> Software\RookieView\Capabilities'

        $failures = New-Object System.Collections.Generic.List[string]
        $capSub = 'Software\RookieView\Capabilities'
        Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey $capSub -ValueName 'ApplicationName' -ExpectedAny @('RookieView') -Label 'Capabilities ApplicationName'
        Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey $capSub -ValueName 'ApplicationDescription' -ExpectedAny @($AppDescEnglish, $AppDescChinese) -Label 'Capabilities ApplicationDescription'
        Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey $capSub -ValueName 'ApplicationIcon' -ExpectedAny @($ExpectedIcon) -Label 'Capabilities ApplicationIcon' -CaseInsensitive
        foreach ($alias in $Aliases) {
            Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey ($capSub + '\FileAssociations') -ValueName $alias.Ext -ExpectedAny @($alias.ProgId) -Label ('Capabilities FileAssociations ' + $alias.Ext)
        }
        Complete-Check -Id 'assoc.capabilities' -Failures $failures -PassDetail ('Capabilities metadata + ' + [string]$Aliases.Count + ' FileAssociations mappings')

        $failures = New-Object System.Collections.Generic.List[string]
        foreach ($ext in $ExcludedExtensions) {
            Test-ValueAbsent -Failures $failures -Root $script:Hkcu -SubKey 'Software\Classes\Applications\rookieview.exe\SupportedTypes' -ValueName $ext -Label ('excluded SupportedTypes ' + $ext)
            Test-ValueAbsent -Failures $failures -Root $script:Hkcu -SubKey 'Software\RookieView\Capabilities\FileAssociations' -ValueName $ext -Label ('excluded FileAssociations ' + $ext)
            Test-KeyAbsent -Failures $failures -Root $script:Hkcu -SubKey ('Software\Classes\SystemFileAssociations\' + $ext + '\shell\RookieView') -Label ('excluded SystemFileAssociations ' + $ext)
            foreach ($owName in @(Get-RegValueNames -Root $script:Hkcu -SubKey ('Software\Classes\' + $ext + '\OpenWithProgids'))) {
                if ($owName -like 'RookieView.*') {
                    Add-Failure -Failures $failures -Message ('excluded OpenWithProgids ' + $ext + ' [' + $owName + ']')
                }
            }
        }
        Complete-Check -Id 'assoc.excluded_extensions' -Failures $failures -PassDetail ('excluded extensions unregistered: ' + ($ExcludedExtensions -join ', '))

        $failures = New-Object System.Collections.Generic.List[string]
        $excludedArchiveExts = @('.rar', '.cbr', '.gz')
        foreach ($alias in $Aliases) {
            if ($excludedArchiveExts -contains $alias.Ext) {
                Add-Failure -Failures $failures -Message ('excluded archive extension leaked into Aliases: ' + $alias.Ext)
            }
        }
        Complete-Check -Id 'assoc.excluded_archive_aliases' -Failures $failures -PassDetail ('excluded archive extensions absent from Aliases/SupportedTypes/OpenWithProgids/FileAssociations/SystemFileAssociations: ' + ($excludedArchiveExts -join ', '))

        $failures = New-Object System.Collections.Generic.List[string]
        foreach ($alias in $Aliases) {
            $afterCr = Get-DefaultValueSnapshot -Root $script:Hkcr -SubKey $alias.Ext
            if (-not (Test-DefaultValueEqual -Before $HkcrBefore[$alias.Ext] -After $afterCr)) {
                Add-Failure -Failures $failures -Message ('HKCR ' + $alias.Ext + ' default value changed after install')
            }
            $afterCu = Get-DefaultValueSnapshot -Root $script:Hkcu -SubKey ('Software\Classes\' + $alias.Ext)
            if (-not (Test-DefaultValueEqual -Before $HkcuBefore[$alias.Ext] -After $afterCu)) {
                Add-Failure -Failures $failures -Message ('HKCU\Software\Classes\' + $alias.Ext + ' default value changed after install')
            }
        }
        Complete-Check -Id 'assoc.no_default_overwrite' -Failures $failures -PassDetail ([string]$Aliases.Count + ' extension defaults unchanged after install (HKCR + HKCU\Software\Classes)')

        $failures = New-Object System.Collections.Generic.List[string]
        $archiveExts = @('.zip', '.cbz', '.7z', '.cb7', '.tar', '.tgz')
        $ctxCheckedExtensions = @()
        foreach ($alias in $Aliases) {
            $ctxKey = 'Software\Classes\SystemFileAssociations\' + $alias.Ext + '\shell\RookieView'
            Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey $ctxKey -ValueName 'MUIVerb' -ExpectedAny @('RookieView') -Label ('Context MUIVerb ' + $alias.Ext)
            Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey $ctxKey -ValueName 'Icon' -ExpectedAny @($ExpectedIcon) -Label ('Context Icon ' + $alias.Ext) -CaseInsensitive
            Test-EmptyStringValue -Failures $failures -Root $script:Hkcu -SubKey $ctxKey -ValueName 'SubCommands' -Label ('Context SubCommands ' + $alias.Ext)
            Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey ($ctxKey + '\shell\open') -ValueName '' -ExpectedAny @($OpenLabelEnglish, $OpenLabelChinese) -Label ('Context Open label ' + $alias.Ext)
            Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey ($ctxKey + '\shell\open\command') -ValueName '' -ExpectedAny @($ExpectedCommand) -Label ('Context Open command ' + $alias.Ext) -CaseInsensitive
            $isArchiveExt = ($archiveExts -contains $alias.Ext)
            if ($isArchiveExt) {
                Test-KeyAbsent -Failures $failures -Root $script:Hkcu -SubKey ($ctxKey + '\shell\slideshow') -Label ('Context archive must not have slideshow ' + $alias.Ext)
            } else {
                Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey ($ctxKey + '\shell\slideshow') -ValueName '' -ExpectedAny @($SlideshowLabelEnglish, $SlideshowLabelChinese) -Label ('Context Slideshow label ' + $alias.Ext)
                Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey ($ctxKey + '\shell\slideshow\command') -ValueName '' -ExpectedAny @($ExpectedSlideshowCommand) -Label ('Context Slideshow command ' + $alias.Ext) -CaseInsensitive
            }
            $ctxCheckedExtensions += $alias.Ext
        }
        Complete-Check -Id 'ctx.systemfileassociations' -Failures $failures -PassDetail (([string]$ctxCheckedExtensions.Count - 6) + ' image file-extension cascading menus + ' + [string]$archiveExts.Count + ' archive menus with Open only (no slideshow)')

        $failures = New-Object System.Collections.Generic.List[string]
        foreach ($archiveExt in $archiveExts) {
            $ctxKey = 'Software\Classes\SystemFileAssociations\' + $archiveExt + '\shell\RookieView'
            Test-KeyAbsent -Failures $failures -Root $script:Hkcu -SubKey ($ctxKey + '\shell\slideshow') -Label ('Archive context subtree slideshow ' + $archiveExt)
            Test-KeyAbsent -Failures $failures -Root $script:Hkcu -SubKey ($ctxKey + '\shell\slideshow\command') -Label ('Archive context subtree slideshow command ' + $archiveExt)
        }
        Complete-Check -Id 'ctx.archives.negative' -Failures $failures -PassDetail ('archive context menus omit slideshow subkeys: ' + ($archiveExts -join ', '))

        $failures = New-Object System.Collections.Generic.List[string]
        $dirKey = 'Software\Classes\Directory\shell\RookieView'
        Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey $dirKey -ValueName 'MUIVerb' -ExpectedAny @('RookieView') -Label 'Directory Context MUIVerb'
        Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey $dirKey -ValueName 'Icon' -ExpectedAny @($ExpectedIcon) -Label 'Directory Context Icon' -CaseInsensitive
        Test-EmptyStringValue -Failures $failures -Root $script:Hkcu -SubKey $dirKey -ValueName 'SubCommands' -Label 'Directory Context SubCommands'
        Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey ($dirKey + '\shell\browse') -ValueName '' -ExpectedAny @($BrowseLabelEnglish, $BrowseLabelChinese) -Label 'Directory Browse label'
        Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey ($dirKey + '\shell\browse\command') -ValueName '' -ExpectedAny @($ExpectedCommand) -Label 'Directory Browse command' -CaseInsensitive
        Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey ($dirKey + '\shell\slideshow') -ValueName '' -ExpectedAny @($SlideshowLabelEnglish, $SlideshowLabelChinese) -Label 'Directory Slideshow label'
        Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey ($dirKey + '\shell\slideshow\command') -ValueName '' -ExpectedAny @($ExpectedSlideshowCommand) -Label 'Directory Slideshow command' -CaseInsensitive
        Complete-Check -Id 'ctx.directory' -Failures $failures -PassDetail 'Directory cascading menu RookieView > Browse folder in RookieView + Start slideshow in RookieView'

        $failures = New-Object System.Collections.Generic.List[string]
        $appQuery = Invoke-RegQueryExitCode -KeyPath 'HKCU\Software\Classes\Applications\rookieview.exe'
        $capQuery = Invoke-RegQueryExitCode -KeyPath 'HKCU\Software\RookieView\Capabilities'
        $RegEvidence['regQueryApplicationsExit'] = $appQuery
        $RegEvidence['regQueryCapabilitiesExit'] = $capQuery
        if ($appQuery -ne 0) { Add-Failure -Failures $failures -Message ('reg query Applications exit=' + [string]$appQuery) }
        if ($capQuery -ne 0) { Add-Failure -Failures $failures -Message ('reg query Capabilities exit=' + [string]$capQuery) }
        Complete-Check -Id 'registry.reg_query' -Failures $failures -PassDetail ('reg.exe query sees Applications\rookieview.exe (exit=' + [string]$appQuery + ') and Software\RookieView\Capabilities (exit=' + [string]$capQuery + ')')

        $ObservedLabels['applicationDescription'] = [string](Get-RegValueInfo -Root $script:Hkcu -SubKey 'Software\RookieView\Capabilities' -ValueName 'ApplicationDescription').value
        $firstExt = $Aliases[0].Ext
        $ObservedLabels['openWithLabel'] = [string](Get-RegValueInfo -Root $script:Hkcu -SubKey ('Software\Classes\SystemFileAssociations\' + $firstExt + '\shell\RookieView\shell\open') -ValueName '').value
        $ObservedLabels['browseLabel'] = [string](Get-RegValueInfo -Root $script:Hkcu -SubKey 'Software\Classes\Directory\shell\RookieView\shell\browse' -ValueName '').value
        $ObservedLabels['slideshowLabel'] = [string](Get-RegValueInfo -Root $script:Hkcu -SubKey ('Software\Classes\SystemFileAssociations\' + $firstExt + '\shell\RookieView\shell\slideshow') -ValueName '').value
        $ObservedLabels['directorySlideshowLabel'] = [string](Get-RegValueInfo -Root $script:Hkcu -SubKey 'Software\Classes\Directory\shell\RookieView\shell\slideshow' -ValueName '').value

        if ($UninstallerPresent) {
            $uninsArgs = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
            $UninstallResult = Invoke-SilentProcess -FilePath $UninsExe -Arguments $uninsArgs -TimeoutMs $TimeoutMs
            $UninstallerRan = $true
            $failures = New-Object System.Collections.Generic.List[string]
            if ($UninstallResult.TimedOut) { Add-Failure -Failures $failures -Message 'uninstaller timed out' }
            if ($UninstallResult.ExitCode -ne 0) { Add-Failure -Failures $failures -Message ('uninstaller exit code=' + [string]$UninstallResult.ExitCode) }
            Complete-Check -Id 'uninstall.exit' -Failures $failures -PassDetail ('silent uninstall exit=0 via ' + $UninsExe)

            $deadline = [DateTime]::UtcNow.AddMilliseconds([Math]::Min($TimeoutMs, 30000))
            while ([DateTime]::UtcNow -lt $deadline) {
                $stillPending = (Test-Path -LiteralPath $UninsExe) -or
                    (Test-RegKeyExists -Root $script:Hkcu -SubKey 'Software\RookieView') -or
                    (Test-RegKeyExists -Root $script:Hkcu -SubKey 'Software\Classes\Applications\rookieview.exe') -or
                    (Test-RegKeyExists -Root $script:Hkcu -SubKey 'Software\Classes\Directory\shell\RookieView')
                if (-not $stillPending) { $UninstallSettled = $true; break }
                Start-Sleep -Milliseconds 150
            }
        } else {
            Add-Check -Id 'uninstall.exit' -Pass $false -Detail ('uninstaller missing: ' + $UninsExe)
        }

        $failures = New-Object System.Collections.Generic.List[string]
        Test-KeyAbsent -Failures $failures -Root $script:Hkcu -SubKey 'Software\RookieView' -Label 'uninstall Software\RookieView'
        Test-KeyAbsent -Failures $failures -Root $script:Hkcu -SubKey 'Software\Classes\Applications\rookieview.exe' -Label 'uninstall Applications\rookieview.exe'
        Test-KeyAbsent -Failures $failures -Root $script:Hkcu -SubKey 'Software\Classes\Directory\shell\RookieView' -Label 'uninstall Directory\shell\RookieView'
        Test-KeyAbsent -Failures $failures -Root $script:Hkcu -SubKey 'Software\Classes\Directory\shell\RookieView\shell\browse' -Label 'uninstall Directory browse'
        Test-KeyAbsent -Failures $failures -Root $script:Hkcu -SubKey 'Software\Classes\Directory\shell\RookieView\shell\slideshow' -Label 'uninstall Directory slideshow'
        Test-ValueAbsent -Failures $failures -Root $script:Hkcu -SubKey 'Software\RegisteredApplications' -ValueName 'RookieView' -Label 'uninstall RegisteredApplications RookieView'
        foreach ($fmt in $Formats) {
            Test-KeyAbsent -Failures $failures -Root $script:Hkcu -SubKey ('Software\Classes\' + $fmt.ProgId) -Label ('uninstall ProgID ' + $fmt.ProgId)
        }
        foreach ($alias in $Aliases) {
            $owSub = 'Software\Classes\' + $alias.Ext + '\OpenWithProgids'
            Test-ValueAbsent -Failures $failures -Root $script:Hkcu -SubKey $owSub -ValueName $alias.ProgId -Label ('uninstall OpenWithProgids ' + $alias.Ext)
            $ctxKey = 'Software\Classes\SystemFileAssociations\' + $alias.Ext + '\shell\RookieView'
            Test-KeyAbsent -Failures $failures -Root $script:Hkcu -SubKey $ctxKey -Label ('uninstall SystemFileAssociations ' + $alias.Ext)
            Test-KeyAbsent -Failures $failures -Root $script:Hkcu -SubKey ($ctxKey + '\shell\open') -Label ('uninstall SystemFileAssociations open ' + $alias.Ext)
            Test-KeyAbsent -Failures $failures -Root $script:Hkcu -SubKey ($ctxKey + '\shell\slideshow') -Label ('uninstall SystemFileAssociations slideshow ' + $alias.Ext)
            $currentOwNames = @(Get-RegValueNames -Root $script:Hkcu -SubKey $owSub)
            $baselineNames = @()
            foreach ($b in $OpenWithBaseline) { if ($b['ext'] -eq $alias.Ext) { $baselineNames = @($b['names']); break } }
            if (-not (Test-NameSetContainsAll -Actual $currentOwNames -Expected $baselineNames)) {
                Add-Failure -Failures $failures -Message ('pre-existing OpenWithProgids values lost for ' + $alias.Ext)
            }
        }
        $currentRegistered = @(Get-RegValueNames -Root $script:Hkcu -SubKey 'Software\RegisteredApplications')
        if (-not (Test-NameSetContainsAll -Actual $currentRegistered -Expected $RegisteredBaseline)) {
            Add-Failure -Failures $failures -Message 'pre-existing Software\RegisteredApplications values lost'
        }
        Complete-Check -Id 'uninstall.cleaned' -Failures $failures -PassDetail 'all RookieView keys/values removed; pre-existing sibling values preserved'

        $residualExtKeys = @()
        $residualOwKeys = @()
        foreach ($alias in $Aliases) {
            $extSub = 'Software\Classes\' + $alias.Ext
            if (Test-RegKeyExists -Root $script:Hkcu -SubKey $extSub) { $residualExtKeys += $alias.Ext }
            if (Test-RegKeyExists -Root $script:Hkcu -SubKey ($extSub + '\OpenWithProgids')) { $residualOwKeys += $alias.Ext }
        }
        $ResidualInfo = [ordered]@{ classExtensionKeysAfterUninstall = $residualExtKeys; openWithProgidsKeysAfterUninstall = $residualOwKeys }

        $failures = New-Object System.Collections.Generic.List[string]
        foreach ($alias in $Aliases) {
            $afterCr = Get-DefaultValueSnapshot -Root $script:Hkcr -SubKey $alias.Ext
            if (-not (Test-DefaultValueEqual -Before $HkcrBefore[$alias.Ext] -After $afterCr)) {
                Add-Failure -Failures $failures -Message ('HKCR ' + $alias.Ext + ' default value changed after uninstall')
            }
            $afterCu = Get-DefaultValueSnapshot -Root $script:Hkcu -SubKey ('Software\Classes\' + $alias.Ext)
            if (-not (Test-DefaultValueEqual -Before $HkcuBefore[$alias.Ext] -After $afterCu)) {
                Add-Failure -Failures $failures -Message ('HKCU\Software\Classes\' + $alias.Ext + ' default value changed after uninstall')
            }
        }
        Complete-Check -Id 'uninstall.defaults_preserved' -Failures $failures -PassDetail ([string]$Aliases.Count + ' extension defaults unchanged after uninstall')

        $failures = New-Object System.Collections.Generic.List[string]
        foreach ($sentinel in $Sentinels) {
            if (-not (Test-UserDataSentinel -Sentinel $sentinel)) {
                Add-Failure -Failures $failures -Message ('user data sentinel missing or changed: ' + $sentinel.File)
            }
        }
        Complete-Check -Id 'uninstall.userdata_preserved' -Failures $failures -PassDetail 'silent uninstall preserved %APPDATA% and %LOCALAPPDATA% RookieView sentinels (user data not deleted)'

        $failures = New-Object System.Collections.Generic.List[string]
        if (Test-Path -LiteralPath $ExpectedExe) { Add-Failure -Failures $failures -Message 'installed rookieview.exe still exists after uninstall' }
        if (Test-Path -LiteralPath $InstalledCodecHostExe) { Add-Failure -Failures $failures -Message 'installed rv-codec-host.exe still exists after uninstall' }
        if (Test-Path -LiteralPath $InstalledLibRawDll) { Add-Failure -Failures $failures -Message 'installed raw_r.dll still exists after uninstall' }
        if (Test-Path -LiteralPath $UninsExe) { Add-Failure -Failures $failures -Message 'unins000.exe still exists after uninstall' }
        Complete-Check -Id 'uninstall.files_removed' -Failures $failures -PassDetail 'installed executables, raw_r.dll, and uninstaller removed'

        $beforePresence = Get-ZeroWritePresence
        $cliResult = Invoke-CliVersion -FilePath $CliFull -TimeoutMs $TimeoutMs
        $afterPresence = Get-ZeroWritePresence
        $failures = New-Object System.Collections.Generic.List[string]
        if (-not (Test-ZeroWritePresenceClean -Presence $beforePresence)) { Add-Failure -Failures $failures -Message 'RookieView registry keys present before portable --version run' }
        if ($cliResult.TimedOut) { Add-Failure -Failures $failures -Message 'portable cli --version timed out' }
        if ($cliResult.ExitCode -ne 0) { Add-Failure -Failures $failures -Message ('portable cli --version exit=' + [string]$cliResult.ExitCode) }
        if (-not $cliResult.StdOut.StartsWith('RookieView ')) { Add-Failure -Failures $failures -Message ('unexpected portable cli --version output [' + $cliResult.StdOut + ']') }
        if (-not (Test-ZeroWritePresenceClean -Presence $afterPresence)) { Add-Failure -Failures $failures -Message 'portable cli --version wrote RookieView registry keys' }
        $PortableResult = [ordered]@{
            cliPath = $CliFull
            exitCode = $cliResult.ExitCode
            timedOut = $cliResult.TimedOut
            stdout = $cliResult.StdOut
            stderr = $cliResult.StdErr
            registryBefore = $beforePresence
            registryAfter = $afterPresence
        }
        Complete-Check -Id 'portable.zero_writes' -Failures $failures -PassDetail ('portable --version output=[' + $cliResult.StdOut + '] exit=0; Software\RookieView and Applications\rookieview.exe absent before and after')
    }
} catch {
    $FatalError = $_.Exception.Message
    Add-Check -Id 'harness' -Pass $false -Detail ('unexpected error: ' + $FatalError)
} finally {
    if ($InstallAttempted -and (-not $UninstallerRan) -and (Test-Path -LiteralPath $UninsExe -PathType Leaf)) {
        try {
            $FallbackUninstallResult = Invoke-SilentProcess -FilePath $UninsExe -Arguments '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -TimeoutMs $TimeoutMs
            $UninstallerRan = $true
            $deadline = [DateTime]::UtcNow.AddMilliseconds([Math]::Min($TimeoutMs, 30000))
            while ([DateTime]::UtcNow -lt $deadline) {
                if (-not (Test-Path -LiteralPath $UninsExe)) { break }
                Start-Sleep -Milliseconds 150
            }
        } catch { }
    }
    foreach ($sentinel in $Sentinels) { Remove-UserDataSentinel -Sentinel $sentinel }
    try {
        if (Test-Path -LiteralPath $InstallDir -PathType Container) {
            $fullInstallDir = [System.IO.Path]::GetFullPath($InstallDir)
            $fullTempRoot = [System.IO.Path]::GetFullPath([System.IO.Path]::GetTempPath())
            $leafName = Split-Path -Leaf $fullInstallDir
            $uninsStillThere = Test-Path -LiteralPath $UninsExe -PathType Leaf
            if ((-not $uninsStillThere) -and $fullInstallDir.StartsWith($fullTempRoot, [System.StringComparison]::OrdinalIgnoreCase) -and $leafName.StartsWith('RookieView-v011-shell-qa-')) {
                Remove-Item -LiteralPath $fullInstallDir -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
    } catch { }
}

$OverallPass = ($script:Checks.Count -gt 0)
foreach ($check in $script:Checks) {
    if (-not [bool]$check['pass']) { $OverallPass = $false }
}

$report = [ordered]@{
    schema = 'rookieview-v011-shell-registration/v1'
    generatedAtUtc = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
    overallPass = $OverallPass
    setupPath = $SetupFull
    cliPath = $CliFull
    installDir = $InstallDir
    install = [ordered]@{
        attempted = $InstallAttempted
        exitCode = $(if ($null -ne $InstallResult) { $InstallResult.ExitCode } else { $null })
        timedOut = $(if ($null -ne $InstallResult) { $InstallResult.TimedOut } else { $null })
        filesPresent = $InstallFilesPresent
        uninstallerPresent = $UninstallerPresent
    }
    uninstall = [ordered]@{
        ran = $UninstallerRan
        exitCode = $(if ($null -ne $UninstallResult) { $UninstallResult.ExitCode } else { $null })
        timedOut = $(if ($null -ne $UninstallResult) { $UninstallResult.TimedOut } else { $null })
        settled = $UninstallSettled
        fallbackExitCode = $(if ($null -ne $FallbackUninstallResult) { $FallbackUninstallResult.ExitCode } else { $null })
    }
    checks = @($script:Checks)
    snapshots = [ordered]@{
        hkcrExtensionDefaults = $HkcrSnapshot
        hkcuClassExtensionDefaults = $HkcuSnapshot
        openWithProgidsBaseline = $OpenWithBaseline
        registeredApplicationsBaselineCount = $RegisteredBaseline.Count
    }
    observedLocalizedLabels = $ObservedLabels
    portable = $PortableResult
    regQueryEvidence = $RegEvidence
    uninstallResidualContainers = $ResidualInfo
    fatalError = $FatalError
}

$writeFailed = $false
try {
    $outDir = Split-Path -Parent $OutPath
    if (-not (Test-Path -LiteralPath $outDir)) { [void](New-Item -ItemType Directory -Path $outDir -Force) }
    $json = ($report | ConvertTo-Json -Depth 10) + [Environment]::NewLine
    [System.IO.File]::WriteAllText($OutPath, $json, [System.Text.UTF8Encoding]::new($false))
} catch {
    $writeFailed = $true
    Write-Output ('[FAIL] harness.json: could not write ' + $OutPath + ': ' + $_.Exception.Message)
}

Write-Output ''
Write-Output '=== RookieView v0.1.1 Shell Registration QA ==='
foreach ($check in $script:Checks) {
    $tag = 'FAIL'
    if ([bool]$check['pass']) { $tag = 'PASS' }
    Write-Output ('[{0}] {1}: {2}' -f $tag, $check['id'], $check['detail'])
}
Write-Output ('OVERALL: ' + $(if ($OverallPass -and (-not $writeFailed)) { 'PASS' } else { 'FAIL' }))
if (-not $writeFailed) { Write-Output ('JSON: ' + $OutPath) }
if ($OverallPass -and (-not $writeFailed)) { exit 0 }
exit 1
