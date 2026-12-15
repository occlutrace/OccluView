# Windows Shell thumbnail provider smoke test. With no -SamplePath it builds
# STL, PLY and OBJ fixtures, compares the direct, stream, offset-stream,
# shell-item and Explorer routes, checks the corrupt-input placeholder and
# exercises a mixed-folder burst; with -SamplePath it compares those routes for
# that file. The generated STL case uses every -Sizes value; PLY and OBJ use 96
# and 256. Requires the provider registered by the MSI (install it first).
# Usage: .\test-thumbnail-provider.ps1 [-SamplePath <file>] [-Sizes 16,32,96,256,1024]
[CmdletBinding()]
param(
    [string]$SamplePath = "",
    [int[]]$Sizes = @(16, 32, 96, 256, 1024)
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$thumbnailProviderClsid = "{9F3A1B2C-4D5E-4F60-8A7B-9C0D1E2F3045}"

function New-SmokeStl {
    param([Parameter(Mandatory = $true)][string]$Directory)

    $path = Join-Path $Directory "occluview-thumbnail-smoke.stl"
    $vertices = @(
        @(-1.0, -1.0, -1.0),
        @(1.0, -1.0, -1.0),
        @(1.0, 1.0, -1.0),
        @(-1.0, 1.0, -1.0),
        @(-1.0, -1.0, 1.0),
        @(1.0, -1.0, 1.0),
        @(1.0, 1.0, 1.0),
        @(-1.0, 1.0, 1.0)
    )
    $triangles = @(
        @(@(0.0, 0.0, -1.0), @(0, 2, 1)),
        @(@(0.0, 0.0, -1.0), @(0, 3, 2)),
        @(@(0.0, 0.0, 1.0), @(4, 5, 6)),
        @(@(0.0, 0.0, 1.0), @(4, 6, 7)),
        @(@(0.0, -1.0, 0.0), @(0, 1, 5)),
        @(@(0.0, -1.0, 0.0), @(0, 5, 4)),
        @(@(1.0, 0.0, 0.0), @(1, 2, 6)),
        @(@(1.0, 0.0, 0.0), @(1, 6, 5)),
        @(@(0.0, 1.0, 0.0), @(2, 3, 7)),
        @(@(0.0, 1.0, 0.0), @(2, 7, 6)),
        @(@(-1.0, 0.0, 0.0), @(3, 0, 4)),
        @(@(-1.0, 0.0, 0.0), @(3, 4, 7))
    )

    $header = [Text.Encoding]::ASCII.GetBytes("OccluView cube STL")
    $array = New-Object byte[] 84
    [Array]::Copy($header, 0, $array, 0, $header.Length)
    [BitConverter]::GetBytes([uint32]$triangles.Count).CopyTo($array, 80)
    $bytes = New-Object System.Collections.Generic.List[byte]
    $bytes.AddRange($array)

    foreach ($triangle in $triangles) {
        $normal = $triangle[0]
        $indices = $triangle[1]
        foreach ($value in $normal) {
            $bytes.AddRange([BitConverter]::GetBytes([single]$value))
        }
        foreach ($vertexIndex in $indices) {
            foreach ($value in $vertices[$vertexIndex]) {
                $bytes.AddRange([BitConverter]::GetBytes([single]$value))
            }
        }
        $bytes.AddRange([byte[]](0, 0))
    }

    [IO.File]::WriteAllBytes($path, $bytes.ToArray())
    return $path
}

function New-TruncatedStl {
    param([Parameter(Mandatory = $true)][string]$Directory)

    $path = Join-Path $Directory "occluview-thumbnail-truncated.stl"
    $bytes = [IO.File]::ReadAllBytes((New-SmokeStl -Directory $Directory))
    $truncatedLength = 128
    if ($bytes.Length -lt $truncatedLength) {
        $truncatedLength = $bytes.Length
    }
    $truncated = New-Object byte[] $truncatedLength
    [Array]::Copy($bytes, 0, $truncated, 0, $truncatedLength)
    [IO.File]::WriteAllBytes($path, $truncated)
    return $path
}

function New-GarbageStl {
    param([Parameter(Mandatory = $true)][string]$Directory)

    # Deterministic non-STL bytes under an .stl name.
    $path = Join-Path $Directory "occluview-thumbnail-garbage.stl"
    $bytes = New-Object byte[] 256
    for ($i = 0; $i -lt $bytes.Length; $i++) {
        $bytes[$i] = [byte]((($i * 73) + 41) % 251)
    }
    [IO.File]::WriteAllBytes($path, $bytes)
    return $path
}

function New-SmokePly {
    param([Parameter(Mandatory = $true)][string]$Directory)

    $path = Join-Path $Directory "occluview-thumbnail-smoke.ply"
    $contents = @'
ply
format ascii 1.0
element vertex 8
property float x
property float y
property float z
property uchar red
property uchar green
property uchar blue
element face 12
property list uchar int vertex_indices
end_header
-1 -1 -1 220 180 105
1 -1 -1 215 170 96
1 1 -1 205 160 88
-1 1 -1 210 166 92
-1 -1 1 235 196 122
1 -1 1 226 184 112
1 1 1 218 176 104
-1 1 1 230 190 118
3 0 2 1
3 0 3 2
3 4 5 6
3 4 6 7
3 0 1 5
3 0 5 4
3 1 2 6
3 1 6 5
3 2 3 7
3 2 7 6
3 3 0 4
3 3 4 7
'@
    [IO.File]::WriteAllText($path, $contents, [Text.UTF8Encoding]::new($false))
    return $path
}

function New-SmokeObj {
    param([Parameter(Mandatory = $true)][string]$Directory)

    $path = Join-Path $Directory "occluview-thumbnail-smoke.obj"
    $contents = @'
# OccluView thumbnail smoke OBJ
v -1.2 -0.8 -0.2 255 216 160
v 1.0 -0.7 -0.4 232 190 128
v 1.2 0.8 -0.1 210 168 104
v -0.8 1.0 0.2 244 202 144
v -0.2 -0.1 1.4 255 230 180
f 1 2 5
f 2 3 5
f 3 4 5
f 4 1 5
f 1 4 3
f 1 3 2
'@
    [IO.File]::WriteAllText($path, $contents, [Text.UTF8Encoding]::new($false))
    return $path
}

function New-NoisyObj {
    param(
        [Parameter(Mandatory = $true)][string]$Directory,
        [string]$Name = "occluview-thumbnail-noisy.obj",
        [int]$MinimumBytes = 819200
    )

    $path = Join-Path $Directory $Name
    $builder = [Text.StringBuilder]::new($MinimumBytes + 4096)
    [void]$builder.AppendLine("mtllib missing-materials.mtl")
    [void]$builder.AppendLine("usemtl scan")
    $invariant = [Globalization.CultureInfo]::InvariantCulture
    $baseIndex = 1
    $tile = 0
    while ($builder.Length -lt $MinimumBytes) {
        $x = ($tile % 192) * 0.25
        $y = [Math]::Floor($tile / 192) * 0.25
        $z = ($tile % 17) * 0.02
        $xText = ([double]$x).ToString("R", $invariant)
        $yText = ([double]$y).ToString("R", $invariant)
        $zText = ([double]$z).ToString("R", $invariant)
        $xInsetText = ([double]($x + 0.18)).ToString("R", $invariant)
        $yInsetText = ([double]($y + 0.18)).ToString("R", $invariant)
        [void]$builder.AppendLine(("vt 0 0"))
        [void]$builder.AppendLine("v $xText $yText $zText 220 180 105")
        [void]$builder.AppendLine(("vt 0.18 0"))
        [void]$builder.AppendLine("v $xInsetText $yText $zText 215 170 96")
        [void]$builder.AppendLine(("vt 0 0.18"))
        [void]$builder.AppendLine("v $xText $yInsetText $zText 235 196 122")
        [void]$builder.AppendLine(("f {0}/{0} {1}/{1} {2}/{2}" -f $baseIndex, ($baseIndex + 1), ($baseIndex + 2)))
        $baseIndex += 3
        $tile += 1
    }

    $payload = [Text.Encoding]::UTF8.GetBytes($builder.ToString())
    $prefixBytes = New-Object System.Collections.Generic.List[byte]
    $prefixBytes.AddRange([byte[]](0xEF, 0xBB, 0xBF))
    $prefixBytes.AddRange([Text.Encoding]::ASCII.GetBytes("# scanner metadata "))
    $prefixBytes.AddRange([byte[]](0x0A))
    $prefix = $prefixBytes.ToArray()
    $bytes = New-Object byte[] ($prefix.Length + $payload.Length)
    [Array]::Copy($prefix, 0, $bytes, 0, $prefix.Length)
    [Array]::Copy($payload, 0, $bytes, $prefix.Length, $payload.Length)
    $decoded = [Text.UTF8Encoding]::new($false, $true).GetString($bytes)
    if (-not $decoded.StartsWith(([string][char]0xFEFF) + "# scanner metadata ", [StringComparison]::Ordinal)) {
        throw "Noisy OBJ fixture must start with its metadata comment after the BOM."
    }
    $firstVertexLine = $decoded.IndexOf("`nv ", [StringComparison]::Ordinal)
    $firstFaceLine = $decoded.IndexOf("`nf ", [StringComparison]::Ordinal)
    if ($firstVertexLine -lt 0 -or $firstFaceLine -lt 0 -or $firstVertexLine -gt $firstFaceLine) {
        throw "Noisy OBJ fixture must define a vertex before its first face."
    }
    [IO.File]::WriteAllBytes($path, $bytes)
    return $path
}

# Add-Type keeps one type per name per session; the MSI lifecycle test runs this script twice.
if (-not ("OccluViewShellThumbnailSmoke" -as [type])) {
    Add-Type -Path (Join-Path $PSScriptRoot "OccluViewShellThumbnailSmoke.cs")
}

function Assert-ThumbnailLooksReal {
    param(
        [Parameter(Mandatory = $true)]$Probe,
        [Parameter(Mandatory = $true)][string]$Label
    )

    $pixelCount = [Math]::Max(1, $Probe.Width * $Probe.Height)
    $minimumVisible = [Math]::Max(6, [int]($pixelCount * 0.02))
    $minimumPrimarySpan = [Math]::Max(6, [int]([Math]::Min($Probe.Width, $Probe.Height) * 0.40))
    $minimumSecondarySpan = [Math]::Max(3, [int]([Math]::Min($Probe.Width, $Probe.Height) * 0.10))
    $primarySpan = [Math]::Max($Probe.ContentWidth, $Probe.ContentHeight)
    $secondarySpan = [Math]::Min($Probe.ContentWidth, $Probe.ContentHeight)

    if ($Probe.VisiblePixels -lt $minimumVisible) {
        throw "$Label did not contain enough visible geometry. $($Probe.Summary())"
    }
    if ($primarySpan -lt $minimumPrimarySpan -or $secondarySpan -lt $minimumSecondarySpan) {
        throw "$Label content bounds were too small for a framed thumbnail. $($Probe.Summary())"
    }
}

function Assert-ThumbnailPair {
    param(
        [Parameter(Mandatory = $true)][string]$Label,
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][int]$Size
    )

    $direct = [OccluViewShellThumbnailSmoke]::ProbeDirect($thumbnailProviderClsid, $Path, $Size)
    $stream = [OccluViewShellThumbnailSmoke]::ProbeDirectFromStream($thumbnailProviderClsid, $Path, $Size)
    $streamOffset = [OccluViewShellThumbnailSmoke]::ProbeDirectFromStreamAtOffset($thumbnailProviderClsid, $Path, $Size, 17)
    $item = [OccluViewShellThumbnailSmoke]::ProbeDirectFromItem($thumbnailProviderClsid, $Path, $Size)
    $shell = [OccluViewShellThumbnailSmoke]::ProbeShell($Path, $Size)
    $shellWarm = [OccluViewShellThumbnailSmoke]::ProbeShell($Path, $Size)

    Assert-ThumbnailLooksReal -Probe $direct -Label "$Label direct provider"
    Assert-ThumbnailLooksReal -Probe $stream -Label "$Label stream provider"
    Assert-ThumbnailLooksReal -Probe $streamOffset -Label "$Label offset stream provider"
    Assert-ThumbnailLooksReal -Probe $item -Label "$Label item provider"
    Assert-ThumbnailLooksReal -Probe $shell -Label "$Label shell path"
    Assert-ThumbnailLooksReal -Probe $shellWarm -Label "$Label warm shell path"

    if ($Size -ge 96) {
        $streamDistance = [OccluViewShellThumbnailSmoke]::HammingDistance($direct.Hash, $stream.Hash)
        $streamOffsetDistance = [OccluViewShellThumbnailSmoke]::HammingDistance($direct.Hash, $streamOffset.Hash)
        $itemDistance = [OccluViewShellThumbnailSmoke]::HammingDistance($direct.Hash, $item.Hash)
        $distance = [OccluViewShellThumbnailSmoke]::HammingDistance($direct.Hash, $shell.Hash)
        $maximumDistance = if ($Size -ge 256) { 14 } else { 18 }
        if ($streamDistance -gt $maximumDistance) {
            throw "Thumbnail stream path drifted for $Label at ${Size}px. Direct=$($direct.Summary()) Stream=$($stream.Summary()) Hamming=$streamDistance max=$maximumDistance"
        }
        if ($streamOffsetDistance -gt $maximumDistance) {
            throw "Thumbnail offset-stream path drifted for $Label at ${Size}px. Direct=$($direct.Summary()) OffsetStream=$($streamOffset.Summary()) Hamming=$streamOffsetDistance max=$maximumDistance"
        }
        if ($itemDistance -gt $maximumDistance) {
            throw "Thumbnail item path drifted for $Label at ${Size}px. Direct=$($direct.Summary()) Item=$($item.Summary()) Hamming=$itemDistance max=$maximumDistance"
        }
        if ($distance -gt $maximumDistance) {
            throw "Thumbnail shell path drifted for $Label at ${Size}px. Direct=$($direct.Summary()) Shell=$($shell.Summary()) Hamming=$distance max=$maximumDistance"
        }
        $warmDistance = [OccluViewShellThumbnailSmoke]::HammingDistance($shell.Hash, $shellWarm.Hash)
        if ($warmDistance -gt 6) {
            throw "Warm shell thumbnail drifted for $Label at ${Size}px. Cold=$($shell.Summary()) Warm=$($shellWarm.Summary()) Hamming=$warmDistance"
        }
        Write-Host "$Label $Size px: stream/direct aligned (hamming=$streamDistance) offset-stream/direct aligned (hamming=$streamOffsetDistance) item/direct aligned (hamming=$itemDistance) shell/direct aligned (hamming=$distance) warm-shell-stable (hamming=$warmDistance) direct=$($direct.Summary()) stream=$($stream.Summary()) streamOffset=$($streamOffset.Summary()) item=$($item.Summary()) shell=$($shell.Summary()) shellWarm=$($shellWarm.Summary())"
        return
    }

    Write-Host "$Label $Size px: visible thumbnail direct=$($direct.Summary()) stream=$($stream.Summary()) streamOffset=$($streamOffset.Summary()) item=$($item.Summary()) shell=$($shell.Summary()) shellWarm=$($shellWarm.Summary())"
}

function Assert-TruncatedStreamFallsBackToPlaceholder {
    param(
        [Parameter(Mandatory = $true)][string]$Directory,
        [Parameter(Mandatory = $true)][int]$Size
    )

    # A corrupt stream must yield a non-empty placeholder that is deterministic,
    # identical for any corrupt file, and different from a real render.
    $truncated = New-TruncatedStl -Directory $Directory
    $garbage = New-GarbageStl -Directory $Directory
    $first = [OccluViewShellThumbnailSmoke]::ProbeDirectFromStream($thumbnailProviderClsid, $truncated, $Size)
    $second = [OccluViewShellThumbnailSmoke]::ProbeDirectFromStream($thumbnailProviderClsid, $truncated, $Size)
    $other = [OccluViewShellThumbnailSmoke]::ProbeDirectFromStream($thumbnailProviderClsid, $garbage, $Size)
    $healthy = [OccluViewShellThumbnailSmoke]::ProbeDirectFromStream($thumbnailProviderClsid, (New-SmokeStl -Directory $Directory), $Size)

    if ($first.VisiblePixels -le 0) {
        throw "Corrupt stream produced an empty thumbnail instead of a placeholder. Actual=$($first.Summary())"
    }
    if ($first.Hash -ne $second.Hash -or $first.VisiblePixels -ne $second.VisiblePixels) {
        throw "Corrupt-stream placeholder is not deterministic. First=$($first.Summary()) Second=$($second.Summary())"
    }
    if ($first.Hash -ne $other.Hash -or $first.VisiblePixels -ne $other.VisiblePixels) {
        throw "Two corrupt files produced different placeholders. Truncated=$($first.Summary()) Garbage=$($other.Summary())"
    }
    if ($first.Hash -eq $healthy.Hash -and $first.VisiblePixels -eq $healthy.VisiblePixels) {
        throw "Corrupt stream rendered like a healthy mesh instead of the placeholder. Actual=$($first.Summary()) Healthy=$($healthy.Summary())"
    }

    Write-Host "corrupt stream placeholder $Size px: deterministic, shared across corrupt inputs, distinct from real renders. actual=$($first.Summary())"
}

function New-SmokeCases {
    param(
        [Parameter(Mandatory = $true)][string]$Directory,
        [Parameter(Mandatory = $true)][int[]]$RequestedSizes
    )

    @(
        [pscustomobject]@{
            Label = "stl"
            Path = New-SmokeStl -Directory $Directory
            Sizes = $RequestedSizes
        }
        [pscustomobject]@{
            Label = "ply"
            Path = New-SmokePly -Directory $Directory
            Sizes = @(96, 256)
        }
        [pscustomobject]@{
            Label = "obj"
            Path = New-SmokeObj -Directory $Directory
            Sizes = @(96, 256)
        }
        [pscustomobject]@{
            Label = "obj-800kb"
            Path = New-NoisyObj -Directory $Directory
            Sizes = @(96, 256)
        }
    )
}

function Assert-MixedFolderBurst {
    param([Parameter(Mandatory = $true)][string]$Directory)

    $burstDirectory = Join-Path $Directory "occluview-thumbnail-mixed"
    New-Item -ItemType Directory -Path $burstDirectory -Force | Out-Null

    $sources = @(
        New-SmokeStl -Directory $burstDirectory
        New-SmokePly -Directory $burstDirectory
        New-SmokeObj -Directory $burstDirectory
        New-NoisyObj -Directory $burstDirectory -Name "occluview-thumbnail-noisy-800kb.obj"
    )

    $requests = New-Object System.Collections.Generic.List[object]
    $addRequest = {
        param([string]$Path, [bool]$Is3d)
        $requests.Add([pscustomobject]@{
            Path = $Path
            Is3d = $Is3d
        })
    }

    $noiseText = @{
        "case-notes.txt" = "noise file"
        "order.html" = "<!doctype html><title>scan case</title><body>case</body>"
        "measurements.csv" = "id,value`n1,2"
        "manifest.json" = "{""kind"":""case"",""count"":2}"
        "readme.md" = "# case"
        "metadata.xml" = "<case><id>1</id></case>"
    }
    foreach ($entry in $noiseText.GetEnumerator()) {
        for ($copy = 0; $copy -lt 3; $copy++) {
            $baseName = [IO.Path]::GetFileNameWithoutExtension($entry.Key)
            $extension = [IO.Path]::GetExtension($entry.Key)
            $noisePath = Join-Path $burstDirectory ("{0}-{1:D2}{2}" -f $baseName, $copy, $extension)
            [IO.File]::WriteAllText($noisePath, $entry.Value, [Text.UTF8Encoding]::new($false))
            & $addRequest $noisePath $false
        }
    }
    for ($copy = 0; $copy -lt 3; $copy++) {
        $pngPath = Join-Path $burstDirectory ("snapshot-{0:D2}.png" -f $copy)
        [IO.File]::WriteAllBytes($pngPath, [Convert]::FromBase64String("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/p9sAAAAASUVORK5CYII="))
        & $addRequest $pngPath $false
        $binPath = Join-Path $burstDirectory ("preview-{0:D2}.bin" -f $copy)
        [IO.File]::WriteAllBytes($binPath, [byte[]](0, 1, 2, 3, 4, 5))
        & $addRequest $binPath $false
    }

    for ($i = 0; $i -lt 96; $i++) {
        $source = $sources[$i % $sources.Count]
        $extension = [IO.Path]::GetExtension($source).ToLowerInvariant()
        $target = Join-Path $burstDirectory ("mixed-{0:D2}{1}" -f $i, $extension)
        Copy-Item -LiteralPath $source -Destination $target -Force
        & $addRequest $target $true
    }

    $allPaths = [string[]]($requests | ForEach-Object { $_.Path })
    $burstSizes = @(96, 256)
    foreach ($size in $burstSizes) {
        $sw = [Diagnostics.Stopwatch]::StartNew()
        $results = [OccluViewShellThumbnailSmoke]::ProbeShellBurstBestEffort($allPaths, $size)
        $sw.Stop()

        if ($results.Length -ne $requests.Count) {
            throw "Mixed folder burst at ${size}px returned $($results.Length) results for $($requests.Count) requests."
        }

        for ($i = 0; $i -lt $results.Length; $i++) {
            $request = $requests[$i]
            $result = $results[$i]
            if ($request.Is3d -and $result.Route -like "shell-miss:*") {
                try {
                    $retry = [OccluViewShellThumbnailSmoke]::ProbeShellForced($request.Path, $size)
                } catch {
                    throw "Mixed folder shell thumbnail failed for ${size}px $([IO.Path]::GetFileName($request.Path)) and did not recover through forced shell extraction. First=$($result.Summary()) Retry=$($_.Exception.GetType().Name): $($_.Exception.Message)"
                }
                Write-Host "mixed folder forced extraction recovered ${size}px $([IO.Path]::GetFileName($request.Path)): first=$($result.Route) retry=$($retry.Summary())"
                $result = $retry
            }
            if (-not $request.Is3d) {
                continue
            }
            Assert-ThumbnailLooksReal -Probe $result -Label ("mixed folder shell thumbnail ${size}px " + [IO.Path]::GetFileName($request.Path))
        }

        $slowest = ($results | Where-Object { $_.ElapsedMs -gt 0 } | Measure-Object -Property ElapsedMs -Maximum).Maximum
        $requestCount = $results.Length
        $threedCount = ($requests | Where-Object { $_.Is3d }).Count
        $noiseCount = $requestCount - $threedCount
        Write-Host "mixed folder burst ${size}px: $requestCount shell requests / $threedCount 3D thumbnails / $noiseCount noise neighbors in $($sw.ElapsedMilliseconds)ms slowest=$slowest ms"
        if ($sw.ElapsedMilliseconds -gt 45000) {
            throw "Mixed folder thumbnail burst at ${size}px was too slow: $($sw.ElapsedMilliseconds)ms"
        }
    }
}

$tempDirectory = $null
try {
    if ([string]::IsNullOrWhiteSpace($SamplePath)) {
        $tempDirectory = Join-Path $env:TEMP ("occluview-thumbnail-smoke-" + [guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Path $tempDirectory -Force | Out-Null
        $cases = New-SmokeCases -Directory $tempDirectory -RequestedSizes $Sizes
    } else {
        $resolvedPath = (Resolve-Path $SamplePath).Path
        $cases = @(
            [pscustomobject]@{
                Label = [IO.Path]::GetExtension($resolvedPath).TrimStart(".").ToLowerInvariant()
                Path = $resolvedPath
                Sizes = $Sizes
            }
        )
    }

    foreach ($case in $cases) {
        foreach ($size in $case.Sizes) {
            if ($size -lt 16 -or $size -gt 1024) {
                throw "Thumbnail smoke size must be in the Windows shell thumbnail range: $size"
            }
            Assert-ThumbnailPair -Label $case.Label -Path $case.Path -Size $size
        }
    }
    if ($null -ne $tempDirectory) {
        Assert-MixedFolderBurst -Directory $tempDirectory
        Assert-TruncatedStreamFallsBackToPlaceholder -Directory $tempDirectory -Size 32
    }
} finally {
    if ($null -ne $tempDirectory -and (Test-Path $tempDirectory)) {
        Remove-Item $tempDirectory -Recurse -Force -ErrorAction SilentlyContinue
    }
}
