# Verifies that build-msi.ps1 restores its environment variables when setup
# fails before the build. Usage: pwsh -File install/test-build-msi-env.ps1
Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function build_msi_restores_environment_on_early_failure {
    $names = @(
        "CARGO_ENCODED_RUSTFLAGS",
        "CMAKE_TOOLCHAIN_FILE",
        "OCCLUVIEW_BASE_CMAKE_TOOLCHAIN_FILE"
    )
    $sentinels = @{
        CARGO_ENCODED_RUSTFLAGS = "test-rustflags"
        CMAKE_TOOLCHAIN_FILE = "test-cmake-toolchain.cmake"
        OCCLUVIEW_BASE_CMAKE_TOOLCHAIN_FILE = "test-base-cmake-toolchain.cmake"
    }
    foreach ($name in $names) {
        [Environment]::SetEnvironmentVariable($name, $sentinels[$name], "Process")
    }
    $snapshot = @{}
    foreach ($name in $names) {
        $snapshot[$name] = [Environment]::GetEnvironmentVariable($name, "Process")
    }

    $previousPath = $env:PATH
    $stubDirectory = Join-Path ([IO.Path]::GetTempPath()) ("occluview-cargo-stub-" + [guid]::NewGuid().ToString("N"))
    try {
        New-Item -ItemType Directory -Path $stubDirectory -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $stubDirectory "cargo.cmd") -Encoding Ascii -Value @(
            "@echo off",
            'if "%~1"=="clean" if "%~2"=="-p" if "%~3"=="manifold-csg-sys" exit /b 1',
            "exit /b 0"
        )
        $env:PATH = "$stubDirectory$([IO.Path]::PathSeparator)$previousPath"
        $failed = $false
        $failureMessage = ""
        try {
            & (Join-Path $PSScriptRoot "build-msi.ps1") -Configuration release -Version 1.2.3
        } catch {
            $failed = $true
            $failureMessage = $_.Exception.Message
        }
        if (-not $failed) {
            throw "build-msi.ps1 did not fail with the cargo stub."
        }
        if ($failureMessage -notmatch "cargo clean could not invalidate the Manifold CMake build") {
            throw "build-msi.ps1 failed before the stubbed cargo clean: $failureMessage"
        }
        foreach ($name in $names) {
            $actual = [Environment]::GetEnvironmentVariable($name, "Process")
            if ($actual -ne $snapshot[$name]) {
                throw "build-msi.ps1 left $name as '$actual' instead of '$($snapshot[$name])'."
            }
        }
    } finally {
        $env:PATH = $previousPath
        Remove-Item -LiteralPath $stubDirectory -Recurse -Force -ErrorAction SilentlyContinue
        foreach ($name in $names) {
            if ($null -eq $snapshot[$name]) {
                Remove-Item "Env:$name" -ErrorAction SilentlyContinue
            } else {
                [Environment]::SetEnvironmentVariable($name, $snapshot[$name], "Process")
            }
        }
    }
}

function build_msi_removes_environment_variables_that_were_absent {
    $names = @(
        "CARGO_ENCODED_RUSTFLAGS",
        "CMAKE_TOOLCHAIN_FILE",
        "OCCLUVIEW_BASE_CMAKE_TOOLCHAIN_FILE"
    )
    foreach ($name in $names) {
        Remove-Item "Env:$name" -ErrorAction SilentlyContinue
    }

    $previousPath = $env:PATH
    $stubDirectory = Join-Path ([IO.Path]::GetTempPath()) ("occluview-cargo-stub-" + [guid]::NewGuid().ToString("N"))
    try {
        New-Item -ItemType Directory -Path $stubDirectory -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $stubDirectory "cargo.cmd") -Encoding Ascii -Value @(
            "@echo off",
            'if "%~1"=="clean" if "%~2"=="-p" if "%~3"=="manifold-csg-sys" exit /b 1',
            "exit /b 0"
        )
        $env:PATH = "$stubDirectory$([IO.Path]::PathSeparator)$previousPath"
        $failed = $false
        $failureMessage = ""
        try {
            & (Join-Path $PSScriptRoot "build-msi.ps1") -Configuration release -Version 1.2.3
        } catch {
            $failed = $true
            $failureMessage = $_.Exception.Message
        }
        if (-not $failed) {
            throw "build-msi.ps1 did not fail with the cargo stub."
        }
        if ($failureMessage -notmatch "cargo clean could not invalidate the Manifold CMake build") {
            throw "build-msi.ps1 failed before the stubbed cargo clean: $failureMessage"
        }
    } finally {
        $env:PATH = $previousPath
        Remove-Item -LiteralPath $stubDirectory -Recurse -Force -ErrorAction SilentlyContinue
    }
    foreach ($name in $names) {
        $actual = [Environment]::GetEnvironmentVariable($name, "Process")
        if ($null -ne $actual) {
            throw "build-msi.ps1 left $name as '$actual' instead of removing it."
        }
    }
}

build_msi_restores_environment_on_early_failure
Write-Host "build_msi_restores_environment_on_early_failure passed."
build_msi_removes_environment_variables_that_were_absent
Write-Host "build_msi_removes_environment_variables_that_were_absent passed."

exit 0
