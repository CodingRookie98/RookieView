#requires -Version 5.1
<#
.SYNOPSIS
    Inspects, NTFS-compresses, or selectively cleans Cargo dev build caches without deleting target/release.
.DESCRIPTION
    Provides safe Windows cache management for RookieView based on Rust 2026 build-cache best practices:
    - Default (no action flags): prints target/ breakdown and NTFS compression status without modifying files.
    - -CleanProfileDev: runs `cargo clean --profile dev` via vcvars64.bat (preserves target/release).
    - -CleanIdeCache: removes target/rust-analyzer and target/flycheck* IDE caches.
    - -CompressNtfs: enables NTFS transparent compression (`compact /c`) on target/debug (and target/rust-analyzer if present).
    - -SweepInstalled / -SweepDays <N>: invokes `cargo-sweep` if installed.
.EXAMPLE
    pwsh -NoProfile -File scripts/ci/clean-dev-cache.ps1
.EXAMPLE
    pwsh -NoProfile -File scripts/ci/clean-dev-cache.ps1 -CleanProfileDev -CompressNtfs
#>
[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [switch]$CleanProfileDev,
    [switch]$CleanIdeCache,
    [switch]$CompressNtfs,
    [switch]$SweepInstalled,
    [int]$SweepDays = 0,
    [string]$VcVars = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat",
    [string]$Cargo = (Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
$targetRoot = Join-Path $repoRoot 'target'

function Get-DirectoryBytes {
    param([Parameter(Mandatory)] [string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) {
        return [int64]0
    }
    $sum = [int64]0
    Get-ChildItem -LiteralPath $Path -Force -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object {
        $sum += $_.Length
    }
    return $sum
}

function Format-Bytes {
    param([Parameter(Mandatory)] [int64]$Bytes)
    if ($Bytes -ge 1GB) { return ('{0:N2} GiB' -f ($Bytes / 1GB)) }
    if ($Bytes -ge 1MB) { return ('{0:N2} MiB' -f ($Bytes / 1MB)) }
    if ($Bytes -ge 1KB) { return ('{0:N2} KiB' -f ($Bytes / 1KB)) }
    return "$Bytes B"
}

function Import-VcVars {
    if (-not (Test-Path -LiteralPath $VcVars -PathType Leaf)) {
        throw "vcvars64.bat not found: $VcVars"
    }
    if (-not (Test-Path -LiteralPath $Cargo -PathType Leaf)) {
        throw "cargo.exe not found: $Cargo"
    }
    $vcEnv = & cmd.exe /d /c "call `"$VcVars`" >nul && set"
    if ($LASTEXITCODE -ne 0) {
        throw "vcvars64.bat failed with exit code $LASTEXITCODE"
    }
    foreach ($line in $vcEnv) {
        $separator = $line.IndexOf('=')
        if ($separator -gt 0) {
            Set-Item -Path ("Env:" + $line.Substring(0, $separator)) -Value $line.Substring($separator + 1)
        }
    }
}

function Show-TargetSummary {
    if (-not (Test-Path -LiteralPath $targetRoot -PathType Container)) {
        Write-Host "target/ does not exist yet at: $targetRoot"
        return
    }
    Write-Host "==> target/ breakdown ($targetRoot):"
    $entries = Get-ChildItem -LiteralPath $targetRoot -Force -Directory -ErrorAction SilentlyContinue | ForEach-Object {
        $bytes = Get-DirectoryBytes -Path $_.FullName
        $compressed = (($_.Attributes -band [System.IO.FileAttributes]::Compressed) -ne 0)
        [pscustomobject]@{
            Name       = $_.Name
            Bytes      = $bytes
            Size       = Format-Bytes -Bytes $bytes
            Compressed = $compressed
        }
    } | Sort-Object -Property Bytes -Descending
    if ($null -eq $entries -or @($entries).Count -eq 0) {
        Write-Host '  (no subdirectories)'
        return
    }
    foreach ($item in $entries) {
        $ntfsFlag = if ($item.Compressed) { ' [NTFS compressed]' } else { '' }
        Write-Host ("  {0,-24} {1,12}{2}" -f $item.Name, $item.Size, $ntfsFlag)
    }
}

Push-Location -LiteralPath $repoRoot
try {
    $anyAction = $CleanProfileDev -or $CleanIdeCache -or $CompressNtfs -or $SweepInstalled -or ($SweepDays -gt 0)
    Show-TargetSummary

    if (-not $anyAction) {
        Write-Host ''
        Write-Host 'Dry inspection only. Useful flags:'
        Write-Host '  -CleanProfileDev   Run `cargo clean --profile dev` (keeps target/release)'
        Write-Host '  -CleanIdeCache     Remove target/rust-analyzer and target/flycheck*'
        Write-Host '  -CompressNtfs      Enable NTFS compression on target/debug (and target/rust-analyzer)'
        Write-Host '  -SweepInstalled    Run `cargo sweep --installed` (requires cargo-sweep)'
        Write-Host '  -SweepDays <N>     Run `cargo sweep --time <N>` (requires cargo-sweep)'
        return
    }

    if ($CleanProfileDev -or $SweepInstalled -or ($SweepDays -gt 0)) {
        Import-VcVars
    }

    if ($CleanProfileDev) {
        if ($PSCmdlet.ShouldProcess($targetRoot, 'cargo clean --profile dev')) {
            Write-Host '==> Running cargo clean --profile dev (preserving target/release)...'
            & $Cargo clean --profile dev
            if ($LASTEXITCODE -ne 0) {
                throw "cargo clean --profile dev failed with exit code $LASTEXITCODE"
            }
        }
    }

    if ($CleanIdeCache) {
        $ideDirs = @()
        $raDir = Join-Path $targetRoot 'rust-analyzer'
        if (Test-Path -LiteralPath $raDir) { $ideDirs += Get-Item -LiteralPath $raDir }
        $ideDirs += Get-ChildItem -LiteralPath $targetRoot -Directory -Filter 'flycheck*' -ErrorAction SilentlyContinue
        foreach ($dir in $ideDirs) {
            if ($PSCmdlet.ShouldProcess($dir.FullName, 'Remove IDE cache directory')) {
                Write-Host "==> Removing $($dir.FullName)..."
                Remove-Item -LiteralPath $dir.FullName -Recurse -Force
            }
        }
    }

    if ($SweepInstalled) {
        if ($PSCmdlet.ShouldProcess($repoRoot, 'cargo sweep --installed')) {
            Write-Host '==> Running cargo sweep --installed...'
            & $Cargo sweep --installed
            if ($LASTEXITCODE -ne 0) {
                throw "cargo sweep --installed failed with exit code $LASTEXITCODE"
            }
        }
    }

    if ($SweepDays -gt 0) {
        if ($PSCmdlet.ShouldProcess($repoRoot, "cargo sweep --time $SweepDays")) {
            Write-Host "==> Running cargo sweep --time $SweepDays..."
            & $Cargo sweep --time $SweepDays
            if ($LASTEXITCODE -ne 0) {
                throw "cargo sweep --time $SweepDays failed with exit code $LASTEXITCODE"
            }
        }
    }

    if ($CompressNtfs) {
        $debugDir = Join-Path $targetRoot 'debug'
        if (-not (Test-Path -LiteralPath $debugDir -PathType Container)) {
            if ($PSCmdlet.ShouldProcess($debugDir, 'Create target/debug directory for NTFS compression')) {
                New-Item -ItemType Directory -Path $debugDir -Force | Out-Null
            }
        }
        $compressDirs = @($debugDir)
        $raDir = Join-Path $targetRoot 'rust-analyzer'
        if (Test-Path -LiteralPath $raDir -PathType Container) {
            $compressDirs += $raDir
        }
        foreach ($dir in $compressDirs) {
            if ($PSCmdlet.ShouldProcess($dir, 'compact /c /s /a /i')) {
                Write-Host "==> Enabling NTFS compression on $dir..."
                & compact.exe /c /s:"$dir" /a /i
                if ($LASTEXITCODE -ne 0) {
                    throw "compact.exe failed on $dir with exit code $LASTEXITCODE"
                }
            }
        }
    }

    Write-Host ''
    Show-TargetSummary
}
finally {
    Pop-Location
}
