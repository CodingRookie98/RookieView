#requires -Version 5.1
<#
.SYNOPSIS
    Byte-level release hard gate: verifies production update key presence and rejects
    debug-only test-update-override markers in the shipped Windows/Linux binaries.
#>
[CmdletBinding()]
param(
    [string]$BinDir = 'target/release'
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if ([System.IO.Path]::IsPathRooted($BinDir)) {
    $ResolvedBinDir = $BinDir
} else {
    $ResolvedBinDir = Join-Path $RepoRoot $BinDir
}
if (-not (Test-Path -LiteralPath $ResolvedBinDir -PathType Container)) {
    throw "Release binary directory not found: $ResolvedBinDir"
}
$ResolvedBinDir = (Resolve-Path -LiteralPath $ResolvedBinDir).Path

$ProductionPublicKey = 'fWo0IMuKQCYcGpcfGgIRSOiCPOqe9Xbmhsk2/zUV0SM='
$ForbiddenMarkers = @(
    'RV_TEST_UPDATE_PUBLIC_KEY_B64',
    'RV_TEST_UPDATE_MANIFEST_FILE',
    'test-update-override'
)
$CodecHostForbiddenMarkers = @(
    '--test-fault',
    '--library-path',
    'emit_oversize_test_frame'
)

try {
    $BinaryEncoding = [System.Text.Encoding]::Latin1
} catch {
    $BinaryEncoding = [System.Text.Encoding]::GetEncoding(28591)
}

function Find-ReleaseBinary {
    param(
        [Parameter(Mandatory = $true)][string]$Name
    )
    $candidates = @(
        (Join-Path $ResolvedBinDir ("$Name.exe")),
        (Join-Path $ResolvedBinDir $Name)
    )
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }
    throw "Required release binary not found in ${ResolvedBinDir}: $Name(.exe)"
}

function Read-BinaryText {
    param(
        [Parameter(Mandatory = $true)][string]$Path
    )
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    return $BinaryEncoding.GetString($bytes)
}

$MainBinary = Find-ReleaseBinary -Name 'rookieview'
$CliBinary = Find-ReleaseBinary -Name 'rookieview-cli'
$UpdaterBinary = Find-ReleaseBinary -Name 'rookieview-updater'
$CodecHostBinary = Find-ReleaseBinary -Name 'rv-codec-host'

$MainText = Read-BinaryText -Path $MainBinary
if ($MainText.IndexOf($ProductionPublicKey, [System.StringComparison]::Ordinal) -lt 0) {
    throw "Release hardening failed: production update public key is missing from $MainBinary"
}

foreach ($binary in @($MainBinary, $CliBinary, $UpdaterBinary, $CodecHostBinary)) {
    $text = if ($binary -eq $MainBinary) { $MainText } else { Read-BinaryText -Path $binary }
    foreach ($marker in $ForbiddenMarkers) {
        if ($text.IndexOf($marker, [System.StringComparison]::Ordinal) -ge 0) {
            throw "Release hardening failed: forbidden marker '$marker' found in $binary"
        }
    }
    if ($binary -eq $CodecHostBinary) {
        foreach ($marker in $CodecHostForbiddenMarkers) {
            if ($text.IndexOf($marker, [System.StringComparison]::Ordinal) -ge 0) {
                throw "Release hardening failed: forbidden codec-host debug marker '$marker' found in $binary"
            }
        }
    }
}

Write-Host "Release hardening byte scan passed: production key present in $MainBinary; no debug override markers in 4 binaries."
exit 0
