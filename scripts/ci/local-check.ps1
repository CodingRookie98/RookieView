#requires -Version 5.1
<#
.SYNOPSIS
    Runs the same four cargo checks as .github/workflows/ci.yml on this Windows machine.
.DESCRIPTION
    Activates the MSVC x64 environment via vcvars64.bat before invoking cargo.
    This is required locally because coreutils' link.exe on PATH conflicts with the MSVC linker.
#>
[CmdletBinding()]
param(
    [string]$VcVars = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat",
    [string]$Cargo = (Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path

if (-not (Test-Path -LiteralPath $VcVars -PathType Leaf)) {
    throw "vcvars64.bat not found: $VcVars"
}
if (-not (Test-Path -LiteralPath $Cargo -PathType Leaf)) {
    throw "cargo.exe not found: $Cargo"
}

# Import the environment block produced by vcvars64.bat into this PowerShell process.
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

function Invoke-CargoStep {
    param(
        [Parameter(Mandatory)] [string]$Name,
        [Parameter(Mandatory)] [string[]]$Arguments
    )

    Write-Host "==> cargo $Name"
    & $Cargo @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "cargo $Name failed with exit code $LASTEXITCODE"
    }
}

Push-Location -LiteralPath $repoRoot
try {
    Invoke-CargoStep -Name 'fmt' -Arguments @('fmt', '--all', '--', '--check')
    Invoke-CargoStep -Name 'clippy' -Arguments @('clippy', '--workspace', '--all-targets', '--all-features', '--locked', '--', '-D', 'warnings')
    Invoke-CargoStep -Name 'test' -Arguments @('test', '--workspace', '--locked')
    Invoke-CargoStep -Name 'build' -Arguments @('build', '--release', '-p', 'rv-app', '--locked')
    Write-Host 'All local CI checks passed.'
}
finally {
    Pop-Location
}
