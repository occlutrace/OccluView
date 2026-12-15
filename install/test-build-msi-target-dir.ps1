# Verifies that build-msi.ps1 reads artifacts and Manifold CMake caches from
# CARGO_TARGET_DIR. Usage: pwsh -File install/test-build-msi-target-dir.ps1
Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function build_msi_honors_cargo_target_dir {
    $previousCargoTargetDir = [Environment]::GetEnvironmentVariable("CARGO_TARGET_DIR")
    $tempRoot = Join-Path ([IO.Path]::GetTempPath()) ("occluview-msi-target-" + [guid]::NewGuid().ToString("N"))
    $fakeRepo = Join-Path $tempRoot "repo"
    $tempTarget = Join-Path $tempRoot "cargo-target"
    try {
        $installDir = Join-Path $fakeRepo "install"
        New-Item -ItemType Directory -Path $installDir -Force | Out-Null
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot "build-msi.ps1") -Destination $installDir
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot "occluview.wxs") -Destination $installDir
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot "shell-pin.json") -Destination $installDir

        $profileDir = Join-Path $tempTarget "x86_64-pc-windows-msvc\release-unwind"
        New-Item -ItemType Directory -Path $profileDir -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $profileDir "occluview.exe") -Encoding Ascii -Value "dummy"
        Set-Content -LiteralPath (Join-Path $profileDir "occluview_shell.dll") -Encoding Ascii -Value "dummy"

        $staleCacheDir = Join-Path $fakeRepo "target\x86_64-pc-windows-msvc\release-unwind\build\manifold-csg-sys-stale\out\build"
        New-Item -ItemType Directory -Path $staleCacheDir -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $staleCacheDir "CMakeCache.txt") -Encoding Ascii -Value "CMAKE_MSVC_RUNTIME_LIBRARY:STRING=MultiThreadedDLL"

        $env:CARGO_TARGET_DIR = $tempTarget
        $errorMessage = $null
        try {
            & (Join-Path $installDir "build-msi.ps1") -SkipBuild -Configuration release -Version 1.2.3 -SignMode none -OutputDir (Join-Path $fakeRepo "dist")
        } catch {
            $errorMessage = $_.Exception.Message
        }
        if ($null -eq $errorMessage) {
            throw "build-msi.ps1 did not reject the stale CMake cache."
        }
        if ($errorMessage -notlike "*Manifold did not produce a CMake cache for x86_64-pc-windows-msvc.*") {
            throw "build-msi.ps1 failed with '$errorMessage' instead of ignoring the stale cache outside CARGO_TARGET_DIR."
        }
    } finally {
        if ($null -eq $previousCargoTargetDir) {
            Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
        } else {
            $env:CARGO_TARGET_DIR = $previousCargoTargetDir
        }
        Remove-Item -LiteralPath $fakeRepo -Recurse -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $tempTarget -Recurse -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}

build_msi_honors_cargo_target_dir
Write-Host "build_msi_honors_cargo_target_dir passed."
