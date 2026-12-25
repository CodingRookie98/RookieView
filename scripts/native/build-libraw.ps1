#requires -Version 5.1
<#
.SYNOPSIS
    Builds LibRaw 0.22.3 (raw_r.dll) from verified upstream source with zero third-party DLL dependencies.
.DESCRIPTION
    Downloads (or reuses cached) LibRaw 0.22.3 and pinned LibRaw-cmake, verifies SHA-256 checksums,
    disables all optional third-party libraries and GPL packs, compiles raw_r.dll via MSVC + CMake,
    copies raw_r.dll to OutDir (default: target/native-libraw), and verifies via dumpbin /dependents
    that only Windows system / MSVC CRT DLLs are linked.
#>
[CmdletBinding()]
param(
    [string]$OutDir = '',
    [string]$WorkDir = '',
    [string]$SourceTarball = '',
    [string]$CmakeTarball = '',
    [string]$VcVars = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$LibRawVersion = '0.22.3'
$LibRawUrl = "https://github.com/LibRaw/LibRaw/archive/refs/tags/${LibRawVersion}.tar.gz"
$LibRawSha256 = '7edf96c5b70cff88980a02ab0fc8af125cb6a4a377985573c654439d9d02355c'

$CmakeCommit = 'eb98e4325aef2ce85d2eb031c2ff18640ca616d3'
$CmakeUrl = "https://github.com/LibRaw/LibRaw-cmake/archive/${CmakeCommit}.tar.gz"
$CmakeSha256 = '3cd218bf6d1254de86e27269541277fbfc5bae57a9002ce0b46fbe2a97088b43'

$RepoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
if ([string]::IsNullOrWhiteSpace($OutDir)) {
    $OutDir = Join-Path $RepoRoot 'target\native-libraw'
} elseif (-not [System.IO.Path]::IsPathRooted($OutDir)) {
    $OutDir = Join-Path $RepoRoot $OutDir
}

if ([string]::IsNullOrWhiteSpace($WorkDir)) {
    $WorkDir = Join-Path $RepoRoot 'target\native-libraw-build'
} elseif (-not [System.IO.Path]::IsPathRooted($WorkDir)) {
    $WorkDir = Join-Path $RepoRoot $WorkDir
}

function Find-VcVars64 {
    param([string]$PreferredPath)

    if (-not [string]::IsNullOrWhiteSpace($PreferredPath) -and (Test-Path -LiteralPath $PreferredPath -PathType Leaf)) {
        return $PreferredPath
    }

    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path -LiteralPath $vswhere -PathType Leaf) {
        $installPath = (& $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null | Select-Object -First 1)
        if (-not [string]::IsNullOrWhiteSpace($installPath)) {
            $candidate = Join-Path $installPath 'VC\Auxiliary\Build\vcvars64.bat'
            if (Test-Path -LiteralPath $candidate -PathType Leaf) {
                return $candidate
            }
        }
    }

    return $null
}

function Initialize-MsvcEnv {
    param([string]$PreferredVcVars)

    $hasCl = $null -ne (Get-Command cl.exe -ErrorAction SilentlyContinue)
    $hasDumpbin = $null -ne (Get-Command dumpbin.exe -ErrorAction SilentlyContinue)
    if ($hasCl -and $hasDumpbin) {
        return
    }

    $resolvedVcVars = Find-VcVars64 -PreferredPath $PreferredVcVars
    if ([string]::IsNullOrWhiteSpace($resolvedVcVars)) {
        throw "vcvars64.bat not found (checked: $PreferredVcVars) and cl.exe/dumpbin.exe not in PATH."
    }

    Write-Host "==> Activating MSVC x64 environment: $resolvedVcVars"
    $vcEnv = & cmd.exe /d /c "call `"$resolvedVcVars`" >nul && set"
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

function Assert-Sha256 {
    param(
        [Parameter(Mandatory)] [string]$FilePath,
        [Parameter(Mandatory)] [string]$ExpectedSha256,
        [Parameter(Mandatory)] [string]$Label
    )

    $actual = (Get-FileHash -LiteralPath $FilePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $ExpectedSha256.ToLowerInvariant()) {
        throw "SHA-256 mismatch for ${Label} ($FilePath): expected $ExpectedSha256, got $actual"
    }
    Write-Host "==> Verified SHA-256 for ${Label}: $actual"
}

function Resolve-Tarball {
    param(
        [string]$ExplicitPath,
        [Parameter(Mandatory)] [string]$CachePath,
        [Parameter(Mandatory)] [string]$Url,
        [Parameter(Mandatory)] [string]$ExpectedSha256,
        [Parameter(Mandatory)] [string]$Label
    )

    if (-not [string]::IsNullOrWhiteSpace($ExplicitPath)) {
        if (-not (Test-Path -LiteralPath $ExplicitPath -PathType Leaf)) {
            throw "Provided tarball for $Label not found: $ExplicitPath"
        }
        $resolved = (Resolve-Path -LiteralPath $ExplicitPath).Path
        Assert-Sha256 -FilePath $resolved -ExpectedSha256 $ExpectedSha256 -Label $Label
        return $resolved
    }

    if (Test-Path -LiteralPath $CachePath -PathType Leaf) {
        $actual = (Get-FileHash -LiteralPath $CachePath -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -eq $ExpectedSha256.ToLowerInvariant()) {
            Write-Host "==> Reusing cached ${Label}: $CachePath"
            return $CachePath
        }
        Write-Warning "Cached $Label failed SHA-256 check; re-downloading."
        Remove-Item -LiteralPath $CachePath -Force
    }

    $cacheParent = Split-Path -Parent $CachePath
    New-Item -ItemType Directory -Path $cacheParent -Force | Out-Null

    Write-Host "==> Downloading $Label from $Url"
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -Uri $Url -OutFile $CachePath -UseBasicParsing
    Assert-Sha256 -FilePath $CachePath -ExpectedSha256 $ExpectedSha256 -Label $Label
    return $CachePath
}

function Assert-CleanDependencies {
    param([Parameter(Mandatory)] [string]$DllPath)

    Write-Host "==> Checking DLL dependencies with dumpbin /dependents: $DllPath"
    $dumpOutput = & dumpbin.exe /dependents $DllPath 2>&1
    if ($LASTEXITCODE -ne 0) {
        throw "dumpbin /dependents failed with exit code $LASTEXITCODE"
    }
    $lines = @($dumpOutput | ForEach-Object { $_.ToString() })
    $lines | ForEach-Object { Write-Host "    $_" }

    $deps = [System.Collections.Generic.List[string]]::new()
    $inDepsSection = $false
    foreach ($line in $lines) {
        if ($line -match 'Image has the following dependencies:') {
            $inDepsSection = $true
            continue
        }
        if ($inDepsSection) {
            if ($line -match 'Summary') {
                break
            }
            $trimmed = $line.Trim()
            if (-not [string]::IsNullOrWhiteSpace($trimmed) -and $trimmed -match '\.dll$') {
                $deps.Add($trimmed)
            }
        }
    }

    if ($deps.Count -eq 0) {
        throw "Failed to parse any DLL dependencies from dumpbin output for $DllPath"
    }

    $forbiddenPattern = '(lcms|zlib|libz|jasper|jpeg|gomp|vcomp|libomp|rawspeed|xml2|dng)'
    $allowedPattern = '^(KERNEL32|WS2_32|USER32|ADVAPI32|SHELL32|OLE32|MPR|MSVCP\d+(_\d+)?|VCRUNTIME\d+(_\d+)?|api-ms-win-.*|ucrtbase)\.dll$'

    foreach ($dep in $deps) {
        if ($dep -match $forbiddenPattern) {
            throw "Forbidden third-party dependency detected in raw_r.dll: $dep"
        }
        if ($dep -notmatch $allowedPattern) {
            throw "Unexpected dependency detected in raw_r.dll (expected only Windows system / MSVC CRT DLLs): $dep"
        }
    }

    Write-Host "==> Dependency gate passed ($($deps.Count) allowed system/CRT DLLs)."
}

Initialize-MsvcEnv -PreferredVcVars $VcVars

$cmakeCmd = Get-Command cmake.exe -ErrorAction SilentlyContinue | Select-Object -First 1
if ($null -eq $cmakeCmd) {
    throw 'cmake.exe was not found on PATH.'
}

$downloadCache = Join-Path $WorkDir 'downloads'
$srcTar = Resolve-Tarball -ExplicitPath $SourceTarball -CachePath (Join-Path $downloadCache "LibRaw-${LibRawVersion}.tar.gz") -Url $LibRawUrl -ExpectedSha256 $LibRawSha256 -Label "LibRaw-${LibRawVersion}.tar.gz"
$cmakeTar = Resolve-Tarball -ExplicitPath $CmakeTarball -CachePath (Join-Path $downloadCache "LibRaw-cmake-${CmakeCommit}.tar.gz") -Url $CmakeUrl -ExpectedSha256 $CmakeSha256 -Label "LibRaw-cmake-${CmakeCommit}.tar.gz"

$extractRoot = Join-Path $WorkDir 'src'
$buildRoot = Join-Path $WorkDir 'build'
if (Test-Path -LiteralPath $extractRoot) {
    Remove-Item -LiteralPath $extractRoot -Recurse -Force
}
if (Test-Path -LiteralPath $buildRoot) {
    Remove-Item -LiteralPath $buildRoot -Recurse -Force
}
New-Item -ItemType Directory -Path $extractRoot, $buildRoot, $OutDir -Force | Out-Null

Write-Host "==> Extracting LibRaw ${LibRawVersion} and LibRaw-cmake"
& tar -xzf $srcTar -C $extractRoot
if ($LASTEXITCODE -ne 0) { throw "tar extract failed for $srcTar" }
& tar -xzf $cmakeTar -C $extractRoot
if ($LASTEXITCODE -ne 0) { throw "tar extract failed for $cmakeTar" }

$librawSrc = Join-Path $extractRoot "LibRaw-${LibRawVersion}"
$cmakeSrc = Join-Path $extractRoot "LibRaw-cmake-${CmakeCommit}"
if (-not (Test-Path -LiteralPath $librawSrc -PathType Container)) {
    throw "Expected extracted directory not found: $librawSrc"
}
if (-not (Test-Path -LiteralPath $cmakeSrc -PathType Container)) {
    throw "Expected extracted directory not found: $cmakeSrc"
}

foreach ($forbiddenDir in @('demosaic-pack-GPL2', 'demosaic-pack-GPL3', 'RawSpeed\Common.cpp')) {
    if (Test-Path -LiteralPath (Join-Path $librawSrc $forbiddenDir)) {
        throw "Forbidden optional/GPL pack present in LibRaw source tree: $forbiddenDir"
    }
}

Copy-Item -LiteralPath (Join-Path $cmakeSrc 'CMakeLists.txt') -Destination (Join-Path $librawSrc 'CMakeLists.txt') -Force
Copy-Item -LiteralPath (Join-Path $cmakeSrc 'cmake') -Destination (Join-Path $librawSrc 'cmake') -Recurse -Force

$cmakeArgs = @(
    '-S', $librawSrc,
    '-B', $buildRoot,
    '--no-warn-unused-cli',
    '-DBUILD_SHARED_LIBS=ON',
    '-DENABLE_EXAMPLES=OFF',
    '-DENABLE_OPENMP=OFF',
    '-DENABLE_LCMS=OFF',
    '-DENABLE_JASPER=OFF',
    '-DENABLE_RAWSPEED=OFF',
    '-DENABLE_DNGSDK=OFF',
    '-DENABLE_DCRAW_DEBUG=OFF',
    '-DENABLE_X3FTOOLS=OFF',
    '-DENABLE_6BY9RPI=OFF',
    '-DCMAKE_DISABLE_FIND_PACKAGE_LCMS2=ON',
    '-DCMAKE_DISABLE_FIND_PACKAGE_Jasper=ON',
    '-DCMAKE_DISABLE_FIND_PACKAGE_ZLIB=ON',
    '-DCMAKE_DISABLE_FIND_PACKAGE_JPEG=ON',
    '-DLIBRAW_INSTALL=OFF'
)

$ninjaCmd = Get-Command ninja.exe -ErrorAction SilentlyContinue | Select-Object -First 1
if ($null -ne $ninjaCmd) {
    $cmakeArgs += @('-G', 'Ninja', '-DCMAKE_BUILD_TYPE=Release')
}

Write-Host "==> Configuring LibRaw ${LibRawVersion} with CMake"
& cmake @cmakeArgs
if ($LASTEXITCODE -ne 0) {
    throw "CMake configure failed with exit code $LASTEXITCODE"
}

Write-Host "==> Building target raw_r (Release)"
& cmake --build $buildRoot --target raw_r --config Release --parallel
if ($LASTEXITCODE -ne 0) {
    throw "CMake build failed with exit code $LASTEXITCODE"
}

$builtDll = Get-ChildItem -LiteralPath $buildRoot -Filter 'raw_r.dll' -Recurse -File | Select-Object -First 1
if ($null -eq $builtDll) {
    throw "raw_r.dll was not produced in $buildRoot"
}

$destDll = Join-Path (Resolve-Path -LiteralPath $OutDir).Path 'raw_r.dll'
Copy-Item -LiteralPath $builtDll.FullName -Destination $destDll -Force
Write-Host "==> Copied $destDll"

Assert-CleanDependencies -DllPath $destDll
Write-Host "==> LibRaw ${LibRawVersion} build complete: $destDll"
