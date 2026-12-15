# Windows Shell preview handler smoke test. Exercises the file, stream and
# shell-item initialization routes in-process and the file and stream routes
# through the low-integrity Prevhost surrogate. Requires the registered shell DLL.
# Usage: .\test-preview-handler.ps1 [-PreviewClsid <clsid>] [-SamplePath <file>] [-Width 640] [-Height 480] [-ResizeWidth 320] [-ResizeHeight 180] [-HoldOpenSeconds 0]
[CmdletBinding()]
param(
    [string]$SamplePath = "",
    [int]$Width = 640,
    [int]$Height = 480,
    [int]$ResizeWidth = 320,
    [int]$ResizeHeight = 180,
    [int]$HoldOpenSeconds = 0,
    [string]$PreviewClsid = "{9F3A1B2C-4D5E-4F60-8A7B-9C0D1E2F3046}"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function New-SmokeStl {
    param([Parameter(Mandatory = $true)][string]$Directory)

    $path = Join-Path $Directory "occluview-preview-smoke.stl"
    $triangles = @(
        @(
            [single]0.0, [single]-0.6, [single]0.8,
            [single]-1.2, [single]-0.7, [single]-0.4,
            [single]1.4, [single]-0.9, [single]-0.6,
            [single]0.1, [single]1.1, [single]0.2
        ),
        @(
            [single]-0.8, [single]0.3, [single]0.9,
            [single]-1.2, [single]-0.7, [single]-0.4,
            [single]0.1, [single]1.1, [single]0.2,
            [single]-0.5, [single]0.0, [single]1.6
        ),
        @(
            [single]0.9, [single]0.2, [single]0.7,
            [single]0.1, [single]1.1, [single]0.2,
            [single]1.4, [single]-0.9, [single]-0.6,
            [single]-0.5, [single]0.0, [single]1.6
        ),
        @(
            [single]0.0, [single]-1.0, [single]-0.2,
            [single]1.4, [single]-0.9, [single]-0.6,
            [single]-1.2, [single]-0.7, [single]-0.4,
            [single]-0.3, [single]-0.2, [single]-1.0
        )
    )
    # Binary STL: 80-byte header, 4-byte triangle count, then 50 bytes per triangle.
    $bytes = New-Object byte[] (84 + (50 * $triangles.Count))
    $header = [Text.Encoding]::ASCII.GetBytes("occluview preview smoke")
    [Array]::Copy($header, 0, $bytes, 0, $header.Length)
    [BitConverter]::GetBytes([uint32]$triangles.Count).CopyTo($bytes, 80)

    $offset = 84
    foreach ($triangle in $triangles) {
        foreach ($value in $triangle) {
            [BitConverter]::GetBytes($value).CopyTo($bytes, $offset)
            $offset += 4
        }
        $offset += 2
    }
    [IO.File]::WriteAllBytes($path, $bytes)
    return $path
}

# Add-Type keeps one type per name per session; the MSI lifecycle test runs this script more than once.
if (-not ("OccluViewShellPreviewSmoke" -as [type])) {
    Add-Type -Path (Join-Path $PSScriptRoot "OccluViewShellPreviewSmoke.cs")
}

$tempDirectory = $null
try {
    if ([string]::IsNullOrWhiteSpace($SamplePath)) {
        $tempDirectory = Join-Path $env:TEMP ("occluview-preview-smoke-" + [guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Path $tempDirectory -Force | Out-Null
        $SamplePath = New-SmokeStl -Directory $tempDirectory
    } else {
        $SamplePath = (Resolve-Path $SamplePath).Path
    }

    if ($Width -lt 64 -or $Height -lt 64 -or $ResizeWidth -lt 64 -or $ResizeHeight -lt 64) {
        throw "Preview smoke dimensions must be at least 64 px."
    }
    if ($HoldOpenSeconds -lt 0) {
        throw "HoldOpenSeconds must not be negative."
    }

    $prevhostFileResult = [OccluViewShellPreviewSmoke]::ProbePrevhost(
        $PreviewClsid,
        $SamplePath,
        $Width,
        $Height
    )
    Write-Host "Prevhost file preview smoke: [$prevhostFileResult]"

    $prevhostStreamResult = [OccluViewShellPreviewSmoke]::ProbePrevhostStream(
        $PreviewClsid,
        $SamplePath,
        $Width,
        $Height
    )
    Write-Host "Prevhost stream preview smoke: [$prevhostStreamResult]"

    $fileResult = [OccluViewShellPreviewSmoke]::Probe(
        $PreviewClsid,
        $SamplePath,
        $Width,
        $Height,
        $ResizeWidth,
        $ResizeHeight,
        $false,
        ($HoldOpenSeconds * 1000)
    )

    $streamResult = [OccluViewShellPreviewSmoke]::Probe(
        $PreviewClsid,
        $SamplePath,
        $Width,
        $Height,
        $ResizeWidth,
        $ResizeHeight,
        $true,
        0
    )

    $itemResult = [OccluViewShellPreviewSmoke]::ProbeFromItem(
        $PreviewClsid,
        $SamplePath,
        $Width,
        $Height,
        $ResizeWidth,
        $ResizeHeight
    )

    Write-Host "Preview smoke: prevhost-file[$prevhostFileResult] prevhost-stream[$prevhostStreamResult] file[$fileResult] stream[$streamResult] item[$itemResult]"
} finally {
    if ($null -ne $tempDirectory) {
        Remove-Item -LiteralPath $tempDirectory -Recurse -Force -ErrorAction SilentlyContinue
    }
}
