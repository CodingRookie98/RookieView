# SPDX-License-Identifier: GPL-3.0-only
<#
.SYNOPSIS
    Package RookieView Windows release artifacts (portable zip with update helper + optional Inno Setup 6 installer + SHA256SUMS.txt).
.PARAMETER Version
    Release SemVer version (e.g. 0.1.0 or v0.1.0).
.PARAMETER ExePath
    Path to the compiled release executable. Defaults to target\release\rookieview.exe (or rv-app.exe).
.PARAMETER LibRawDllPath
    Path to the compiled LibRaw 0.22.3 dynamic library. Defaults to target\native-libraw\raw_r.dll.
.PARAMETER OutputDir
    Directory where artifacts and SHA256SUMS.txt are written. Defaults to <repo>\dist.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Version,

    [string]$ExePath = "",

    [string]$LibRawDllPath = "",

    [string]$OutputDir = ""
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function Resolve-CleanVersion {
    param([string]$RawVersion)
    $clean = $RawVersion.Trim()
    if ($clean.StartsWith("v")) {
        $clean = $clean.Substring(1)
    }
    $semverPattern = '^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(?:0|[1-9]\d*|\d*[a-zA-Z-][0-9a-zA-Z-]*)(?:\.(?:0|[1-9]\d*|\d*[a-zA-Z-][0-9a-zA-Z-]*))*)?(?:\+[0-9a-zA-Z-]+(?:\.[0-9a-zA-Z-]+)*)?$'
    if ($clean -notmatch $semverPattern) {
        throw "Invalid SemVer version: '$RawVersion'"
    }
    return $clean
}

function Find-IsccExecutable {
    $onPath = Get-Command "ISCC.exe" -ErrorAction SilentlyContinue
    if ($null -ne $onPath) {
        return $onPath.Source
    }

    $candidates = @(
        (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6\ISCC.exe"),
        (Join-Path $env:ProgramFiles "Inno Setup 6\ISCC.exe"),
        (Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe")
    )
    foreach ($candidate in $candidates) {
        if (-not [string]::IsNullOrWhiteSpace($candidate) -and (Test-Path -LiteralPath $candidate -PathType Leaf)) {
            return $candidate
        }
    }
    return $null
}

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$CleanVersion = Resolve-CleanVersion -RawVersion $Version

if ([string]::IsNullOrWhiteSpace($ExePath)) {
    $primaryExe = Join-Path $RepoRoot "target\release\rookieview.exe"
    $fallbackExe = Join-Path $RepoRoot "target\release\rv-app.exe"
    if (Test-Path -LiteralPath $primaryExe -PathType Leaf) {
        $ExePath = $primaryExe
    } elseif (Test-Path -LiteralPath $fallbackExe -PathType Leaf) {
        $ExePath = $fallbackExe
    } else {
        throw "Release executable not found at '$primaryExe' or '$fallbackExe'. Pass -ExePath explicitly."
    }
}

$ResolvedExePath = (Resolve-Path -LiteralPath $ExePath).Path
if (-not (Test-Path -LiteralPath $ResolvedExePath -PathType Leaf)) {
    throw "Release executable does not exist: '$ResolvedExePath'"
}

$CliExePath = Join-Path (Split-Path -Parent $ResolvedExePath) "rookieview-cli.exe"
if (-not (Test-Path -LiteralPath $CliExePath -PathType Leaf)) {
    throw "Console companion executable not found at '$CliExePath'. Build the rv-app package to produce both binaries."
}

$UpdaterExePath = Join-Path (Split-Path -Parent $ResolvedExePath) "rookieview-updater.exe"
if (-not (Test-Path -LiteralPath $UpdaterExePath -PathType Leaf)) {
    throw "Portable update helper not found at '$UpdaterExePath'. Build the rv-app package to produce all binaries."
}

$CodecHostExePath = Join-Path (Split-Path -Parent $ResolvedExePath) "rv-codec-host.exe"
if (-not (Test-Path -LiteralPath $CodecHostExePath -PathType Leaf)) {
    throw "Isolated RAW codec host not found at '$CodecHostExePath'. Build the rv-codec-host package before packaging."
}

if ([string]::IsNullOrWhiteSpace($LibRawDllPath)) {
    $LibRawDllPath = Join-Path $RepoRoot "target\native-libraw\raw_r.dll"
} elseif (-not [System.IO.Path]::IsPathRooted($LibRawDllPath)) {
    $LibRawDllPath = Join-Path $RepoRoot $LibRawDllPath
}
if (-not (Test-Path -LiteralPath $LibRawDllPath -PathType Leaf)) {
    throw "Bundled LibRaw dynamic library not found at '$LibRawDllPath'. Run scripts\native\build-libraw.ps1 or pass -LibRawDllPath explicitly."
}
$ResolvedLibRawDllPath = (Resolve-Path -LiteralPath $LibRawDllPath).Path

$HardeningScript = Join-Path $PSScriptRoot "check-release-hardening.ps1"
if (-not (Test-Path -LiteralPath $HardeningScript -PathType Leaf)) {
    throw "Release hardening gate script missing: '$HardeningScript'"
}
& $HardeningScript -BinDir (Split-Path -Parent $ResolvedExePath)
if ($LASTEXITCODE -ne 0) {
    throw "Release hardening byte scan failed with exit code $LASTEXITCODE"
}

if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    $OutputDir = Join-Path $RepoRoot "dist"
}
if (-not (Test-Path -LiteralPath $OutputDir)) {
    New-Item -ItemType Directory -Path $OutputDir -Force | Out-Null
}
$ResolvedOutputDir = (Resolve-Path -LiteralPath $OutputDir).Path

$ComplianceFiles = @(
    "LICENSE",
    "NOTICE",
    "THIRD_PARTY_NOTICES.md",
    "THIRD_PARTY_LICENSES.txt",
    "ATTRIBUTION.md"
)
foreach ($doc in $ComplianceFiles) {
    $docPath = Join-Path $RepoRoot $doc
    if (-not (Test-Path -LiteralPath $docPath -PathType Leaf)) {
        throw "Required compliance file missing: '$docPath'"
    }
}

$ProducedArtifacts = [System.Collections.Generic.List[string]]::new()

# 1. Portable ZIP (explicitly includes portable.flag + compliance docs + app/CLI/update-helper executables)
$ZipName = "RookieView-v$CleanVersion-win-x64.zip"
$ZipPath = Join-Path $ResolvedOutputDir $ZipName
$StageDir = Join-Path ([System.IO.Path]::GetTempPath()) ("rookieview-portable-" + [guid]::NewGuid().ToString("N"))

try {
    New-Item -ItemType Directory -Path $StageDir -Force | Out-Null
    Copy-Item -LiteralPath $ResolvedExePath -Destination (Join-Path $StageDir "rookieview.exe") -Force
    Copy-Item -LiteralPath $CliExePath -Destination (Join-Path $StageDir "rookieview-cli.exe") -Force
    Copy-Item -LiteralPath $UpdaterExePath -Destination (Join-Path $StageDir "rookieview-updater.exe") -Force
    Copy-Item -LiteralPath $CodecHostExePath -Destination (Join-Path $StageDir "rv-codec-host.exe") -Force
    Copy-Item -LiteralPath $ResolvedLibRawDllPath -Destination (Join-Path $StageDir "raw_r.dll") -Force
    foreach ($doc in $ComplianceFiles) {
        Copy-Item -LiteralPath (Join-Path $RepoRoot $doc) -Destination (Join-Path $StageDir $doc) -Force
    }
    # Empty portable.flag marks the portable copy so config/cache stay local to <exe_dir>/data/.
    [System.IO.File]::WriteAllBytes((Join-Path $StageDir "portable.flag"), [byte[]]@())

    if (Test-Path -LiteralPath $ZipPath) {
        Remove-Item -LiteralPath $ZipPath -Force
    }
    Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipPath -CompressionLevel Optimal -Force
    $ProducedArtifacts.Add($ZipPath)
    Write-Host "Created portable archive: $ZipPath"
}
finally {
    if (Test-Path -LiteralPath $StageDir) {
        Remove-Item -LiteralPath $StageDir -Recurse -Force
    }
}

# 2. Optional Inno Setup 6 Windows Installer (.exe)
$IssPath = Join-Path $RepoRoot "installer\windows\rookieview.iss"
if (-not (Test-Path -LiteralPath $IssPath -PathType Leaf)) {
    throw "Inno Setup script missing: '$IssPath'"
}

$IsccExe = Find-IsccExecutable
if ($null -ne $IsccExe) {
    $SetupBaseName = "RookieView-v$CleanVersion-win-x64-setup"
    $SetupPath = Join-Path $ResolvedOutputDir "$SetupBaseName.exe"
    Write-Host "Invoking Inno Setup compiler: $IsccExe"
    & $IsccExe `
        "/DAppVersion=$CleanVersion" `
        "/DRepoRoot=$RepoRoot" `
        "/DSourceExe=$ResolvedExePath" `
        "/DSourceCliExe=$CliExePath" `
        "/DSourceCodecHostExe=$CodecHostExePath" `
        "/DSourceLibRawDll=$ResolvedLibRawDllPath" `
        "/DOutputDir=$ResolvedOutputDir" `
        "/DOutputBaseFilename=$SetupBaseName" `
        $IssPath
    if ($LASTEXITCODE -ne 0) {
        throw "ISCC.exe failed with exit code $LASTEXITCODE"
    }
    if (-not (Test-Path -LiteralPath $SetupPath -PathType Leaf)) {
        throw "Expected installer output not found: '$SetupPath'"
    }
    $ProducedArtifacts.Add($SetupPath)
    Write-Host "Created Windows installer: $SetupPath"
}
else {
    Write-Host "Inno Setup 6 (ISCC.exe) not found on PATH or standard install directories; skipping .exe installer build."
}

# 3. Generate SHA256SUMS.txt (lowercase 64-char hex)
$ChecksumLines = [System.Collections.Generic.List[string]]::new()
$SortedArtifacts = $ProducedArtifacts | Sort-Object { [System.IO.Path]::GetFileName($_) }
foreach ($artifact in $SortedArtifacts) {
    $hash = (Get-FileHash -LiteralPath $artifact -Algorithm SHA256).Hash.ToLowerInvariant()
    $name = [System.IO.Path]::GetFileName($artifact)
    $ChecksumLines.Add("$hash  $name")
}

$SumsPath = Join-Path $ResolvedOutputDir "SHA256SUMS.txt"
$Utf8NoBom = [System.Text.UTF8Encoding]::new($false)
[System.IO.File]::WriteAllText($SumsPath, ($ChecksumLines -join "`n") + "`n", $Utf8NoBom)
Write-Host "Wrote SHA-256 manifest: $SumsPath"
