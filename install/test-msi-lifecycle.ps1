<#
.SYNOPSIS
    Install, upgrade and uninstall the Windows MSI on this machine.

.DESCRIPTION
    Requires an elevated 64-bit Windows host. Installs the MSI named by
    -MsiPath, or the newest *.msi in dist/, then checks the installed payload,
    the machine-wide shell registration and the thumbnail and preview smokes.
    Optional paths add a pinned legacy migration, a major upgrade with a live
    preview holder, and a downgrade that Windows Installer must block.

    An install over a product with the same UpgradeCode and an equal or lower
    version performs a major upgrade, including one present before the run; a
    newer version blocks the install. The failure path uninstalls the first
    registered OccluView product.

.PARAMETER MsiPath
    MSI to install. Defaults to the newest *.msi in dist/.

.PARAMETER LegacyUpgradeMsiPath
    Older MSI with the legacy ProgIDs to install first, to migrate from it.

.PARAMETER UpgradeMsiPath
    Newer MSI to install over the current product while a preview holder keeps
    the shell DLL loaded.

.PARAMETER DowngradeMsiPath
    Lower-version MSI that Windows Installer must reject with exit code 1603.

.PARAMETER Diagnostic
    Expects a diagnostic MSI: checks the symbol and helper payload and that the
    per-user ShellEventLogEnabled switch is not changed.
#>
[CmdletBinding()]
param(
    [string]$MsiPath = "",
    [string]$LegacyUpgradeMsiPath = "",
    [string]$UpgradeMsiPath = "",
    [string]$DowngradeMsiPath = "",
    [switch]$Diagnostic
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

# The package is x64: a 32-bit host reads Program Files (x86) and the WOW6432Node registry view.
if (-not [Environment]::Is64BitProcess) {
    throw "Run this smoke in 64-bit PowerShell: a 32-bit host reads Program Files (x86) and the WOW6432Node registry view."
}

# A machine-wide install needs an elevated token; a filtered token fails in msiexec
# after the run has already started.
$principal = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw "Run this smoke from an elevated PowerShell session."
}

$supportedExtensions = @("stl", "ply", "obj", "glb", "off")
# Extensions whose associations and ShellEx keys the installer owns machine-wide.
$ownedExtensions = @("stl", "ply", "obj", "glb", "off")
# Empty while every supported extension is owned; the branch below keeps the
# check for offered-only extensions when one returns.
$offeredOnlyExtensions = @()
# Extensions checked to stay unregistered: no thumbnail or preview ShellEx
# entry and no OpenWith ProgID for a shipped format.
$deferredExtensions = @("gltf", "3mf")
$formatProgIds = @{
    stl = "MeshFile.STL"
    ply = "MeshFile.PLY"
    obj = "MeshFile.OBJ"
    glb = "MeshFile.GLB"
    off = "MeshFile.OFF"
}
$formatFriendlyNames = @{
    "MeshFile.STL" = "STL File"
    "MeshFile.PLY" = "PLY File"
    "MeshFile.OBJ" = "OBJ File"
    "MeshFile.GLB" = "GLB File"
    "MeshFile.OFF" = "OFF File"
}
$legacyFormatProgIds = @{
    stl = "OccluView.Mesh.STL"
    ply = "OccluView.Mesh.PLY"
    obj = "OccluView.Mesh.OBJ"
    glb = "OccluView.Mesh.GLB"
}
$thumbnailCategory = "{E357FCCD-A995-4576-B01F-234630154E96}"
$previewCategory = "{8895B1C6-B41F-4C1C-A562-0D564250836F}"
$shellClsid = "{9F3A1B2C-4D5E-4F60-8A7B-9C0D1E2F3045}"
$previewClsid = "{9F3A1B2C-4D5E-4F60-8A7B-9C0D1E2F3046}"
$prevhostAppId = "{6D2B5079-2F0B-48DD-AB7F-97CEC514D30B}"
$productName = "OccluView 3D Viewer"
$capabilitiesPath = "HKLM:\Software\OccluTrace\OccluView\Capabilities"
$fileAssociationsPath = "$capabilitiesPath\FileAssociations"
$applicationsPath = "HKLM:\Software\Classes\Applications\occluview.exe"
$systemFileAssociationsPath = "HKLM:\Software\Classes\SystemFileAssociations"
$approvedShellExtensionsPath = "HKLM:\Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved"
$previewHandlersPath = "HKLM:\Software\Microsoft\Windows\CurrentVersion\PreviewHandlers"
$installDir = Join-Path ${env:ProgramFiles} "OccluView"
$appExe = Join-Path $installDir "occluview.exe"
$shellDll = Join-Path $installDir "occluview_shell.dll"
$diagnosticDir = Join-Path $installDir "Diagnostics"
$diagnosticRegistryPath = "HKCU:\Software\OccluTrace\OccluView\Diagnostics"
# Every format uses the same installed icon file.
$formatIconPath = Join-Path $installDir "occluview-3d.ico"
$startMenuDir = Join-Path ${env:ProgramData} "Microsoft\Windows\Start Menu\Programs\OccluView"

function Resolve-MsiPath {
    param([string]$Path)

    if (-not [string]::IsNullOrWhiteSpace($Path)) {
        return (Resolve-Path $Path).Path
    }

    $repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
    $distDir = Join-Path $repoRoot "dist"
    if (-not (Test-Path $distDir)) {
        throw "No MSI found under dist/. Pass -MsiPath explicitly."
    }
    $candidate = Get-ChildItem -Path $distDir -Filter "*.msi" -File |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
    if ($null -eq $candidate) {
        throw "No MSI found under dist/. Pass -MsiPath explicitly."
    }
    return $candidate.FullName
}

function Get-MsiExecExitCode {
    param([Parameter(Mandatory = $true)][string]$Arguments, [Parameter(Mandatory = $true)][string]$LogPath)

    $process = Start-Process -FilePath "msiexec.exe" -ArgumentList "$Arguments /l*v `"$LogPath`"" -Wait -PassThru
    return $process.ExitCode
}

function Write-MsiLogTail {
    param([Parameter(Mandatory = $true)][string]$LogPath)

    if (Test-Path $LogPath) {
        Get-Content $LogPath -Tail 120 | Write-Host
    }
}

function Invoke-MsiExec {
    param(
        [Parameter(Mandatory = $true)][string]$Arguments,
        [Parameter(Mandatory = $true)][string]$LogPath
    )

    $exitCode = Get-MsiExecExitCode -Arguments $Arguments -LogPath $LogPath
    if ($exitCode -ne 0 -and $exitCode -ne 3010) {
        Write-MsiLogTail -LogPath $LogPath
        throw "msiexec failed with exit code $exitCode. Log: $LogPath"
    }
}

function Invoke-MsiExecExpectFailure {
    param(
        [Parameter(Mandatory = $true)][string]$Arguments,
        [Parameter(Mandatory = $true)][string]$LogPath
    )

    $exitCode = Get-MsiExecExitCode -Arguments $Arguments -LogPath $LogPath
    if ($exitCode -ne 1603) {
        Write-MsiLogTail -LogPath $LogPath
        throw "Expected Windows Installer downgrade block 1603, got $exitCode. Log: $LogPath"
    }
    Write-Host "Blocked downgrade exited as expected with 1603."
}

function Start-ActivePreviewHost {
    $readyMarker = "PREVIEW_HOLD_READY"
    $workDir = Join-Path $env:TEMP ("occluview-preview-upgrade-" + [guid]::NewGuid().ToString("N"))
    $stdoutPath = Join-Path $workDir "preview.stdout.log"
    $stderrPath = Join-Path $workDir "preview.stderr.log"
    $process = $null
    New-Item -ItemType Directory -Path $workDir -Force | Out-Null

    try {
        $currentHost = Get-Process -Id $PID -ErrorAction Stop
        $previewSmokePath = Join-Path $PSScriptRoot "test-preview-handler.ps1"
        $startArgs = @{
            FilePath = $currentHost.Path
            ArgumentList = @("-NoLogo", "-NoProfile", "-NonInteractive", "-File", ('"{0}"' -f $previewSmokePath), "-HoldOpenSeconds", "90")
            RedirectStandardOutput = $stdoutPath
            RedirectStandardError = $stderrPath
            PassThru = $true
        }
        $process = Start-Process @startArgs

        $deadline = [Diagnostics.Stopwatch]::StartNew()
        while ($deadline.Elapsed.TotalSeconds -lt 45) {
            $process.Refresh()
            if ($process.HasExited) {
                $stdout = if (Test-Path $stdoutPath) { Get-Content -Raw $stdoutPath } else { "" }
                $stderr = if (Test-Path $stderrPath) { Get-Content -Raw $stderrPath } else { "" }
                throw "Preview-holder exited before activation (exit $($process.ExitCode)). stdout: $stdout stderr: $stderr"
            }
            if ((Test-Path $stdoutPath) -and (Select-String -Path $stdoutPath -SimpleMatch -Quiet $readyMarker)) {
                return [pscustomobject]@{
                    Process = $process
                    WorkDir = $workDir
                    StdoutPath = $stdoutPath
                    StderrPath = $stderrPath
                }
            }
            Start-Sleep -Milliseconds 250
        }
        throw "Preview-holder did not report $readyMarker within 45 seconds."
    } catch {
        if ($null -ne $process -and -not $process.HasExited) {
            Stop-Process -Id $process.Id -Force
        }
        Remove-Item -LiteralPath $workDir -Recurse -Force -ErrorAction SilentlyContinue
        throw
    }
}

function Assert-ActivePreviewHost {
    param([Parameter(Mandatory = $true)]$Holder)

    $Holder.Process.Refresh()
    if ($Holder.Process.HasExited) {
        $stdout = if (Test-Path $Holder.StdoutPath) { Get-Content -Raw $Holder.StdoutPath } else { "" }
        $stderr = if (Test-Path $Holder.StderrPath) { Get-Content -Raw $Holder.StderrPath } else { "" }
        throw "Preview-holder exited during the MSI upgrade (exit $($Holder.Process.ExitCode)). stdout: $stdout stderr: $stderr"
    }
}

function Stop-ActivePreviewHost {
    param([Parameter(Mandatory = $true)]$Holder)

    if ($null -ne $Holder.Process) {
        $Holder.Process.Refresh()
        if (-not $Holder.Process.HasExited) {
            Stop-Process -Id $Holder.Process.Id -Force
            $Holder.Process.WaitForExit()
        }
    }
    Remove-Item -LiteralPath $Holder.WorkDir -Recurse -Force -ErrorAction SilentlyContinue
}

function New-MsiLogPathMarker {
    # A fixed-name log under the user's TEMP is a symlink target for the elevated
    # msiexec; create the marker without following an existing link.
    $path = Join-Path $env:TEMP "occluview-msi-install.log"
    if ($null -ne (Get-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue)) {
        [System.IO.File]::Delete($path)
    }
    $bytes = [System.Text.Encoding]::UTF8.GetBytes("occluview-msi-install.log marker")
    $stream = [System.IO.File]::Open($path, [System.IO.FileMode]::CreateNew, [System.IO.FileAccess]::Write)
    try {
        $stream.Write($bytes, 0, $bytes.Length)
    } finally {
        $stream.Dispose()
    }
    return [pscustomobject]@{
        Path = $path
        Bytes = $bytes
    }
}

function Remove-MsiLogPathMarker {
    param([Parameter(Mandatory = $true)]$Marker)

    Remove-Item -LiteralPath $Marker.Path -Force -ErrorAction SilentlyContinue
}

function Assert-MsiLogsNeverUseAPredictableTempPath {
    param([Parameter(Mandatory = $true)]$Marker)

    try {
        $actual = [System.IO.File]::ReadAllBytes($Marker.Path)
        if ([System.Convert]::ToBase64String($actual) -cne [System.Convert]::ToBase64String($Marker.Bytes)) {
            throw "A fixed-name installer log rewrote $($Marker.Path)."
        }
        Remove-Item -LiteralPath $Marker.Path -Force
        $stray = @(Get-ChildItem -LiteralPath $env:TEMP -Filter "occluview-msi-*.log" -File)
        if ($stray.Count -ne 0) {
            throw "Installer logs were written directly under $env:TEMP`: $($stray.Name -join ', ')"
        }
    } finally {
        Remove-MsiLogPathMarker $Marker
    }
}

function Get-RegistryDefault {
    param([Parameter(Mandatory = $true)][string]$Path)

    $item = Get-Item -Path $Path -ErrorAction Stop
    return $item.GetValue("")
}

function Get-RegistryNamedValue {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][string]$Name
    )

    $item = Get-Item -Path $Path -ErrorAction Stop
    return $item.GetValue($Name, $null)
}

function Assert-PathExists {
    param([Parameter(Mandatory = $true)][string]$Path)

    if (-not (Test-Path $Path)) {
        throw "Expected path to exist: $Path"
    }
}

function Assert-PathAbsent {
    param([Parameter(Mandatory = $true)][string]$Path)

    if (Test-Path $Path) {
        throw "Expected path to be absent: $Path"
    }
}

function Assert-Equals {
    param(
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Actual,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Expected,
        [Parameter(Mandatory = $true)][string]$Label
    )

    if ($Actual -ne $Expected) {
        throw "$Label mismatch. Expected '$Expected', got '$Actual'."
    }
}

function Assert-RegistryDefaultNotEquals {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Forbidden,
        [Parameter(Mandatory = $true)][string]$Label
    )

    if (-not (Test-Path $Path)) {
        return
    }

    $actual = Get-RegistryDefault $Path
    if ($actual -eq $Forbidden) {
        throw "$Label must not be '$Forbidden'."
    }
}

function Assert-RegistryNamedValueAbsent {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][string]$Name,
        [Parameter(Mandatory = $true)][string]$Label
    )

    if (-not (Test-Path $Path)) {
        return
    }

    $value = Get-RegistryNamedValue $Path $Name
    if ($null -ne $value) {
        throw "$Label must be absent, got '$value'."
    }
}

function Get-DiagnosticSwitchState {
    $keyExists = Test-Path $diagnosticRegistryPath
    $value = if ($keyExists) {
        Get-RegistryNamedValue $diagnosticRegistryPath "ShellEventLogEnabled"
    } else {
        $null
    }
    return [pscustomobject]@{
        KeyExists = $keyExists
        Value = $value
    }
}

function Assert-DiagnosticSwitchUnchanged {
    param([Parameter(Mandatory = $true)]$Expected)

    $actual = Get-DiagnosticSwitchState
    if ($actual.KeyExists -ne $Expected.KeyExists -or $actual.Value -ne $Expected.Value) {
        throw "Diagnostic MSI changed the current user's ShellEventLogEnabled switch."
    }
}

function Assert-DiagnosticPayload {
    foreach ($path in @(
        (Join-Path $diagnosticDir "occluview.pdb"),
        (Join-Path $diagnosticDir "occluview_shell.pdb"),
        (Join-Path $diagnosticDir "Enable-PreviewDiagnostics.ps1"),
        (Join-Path $diagnosticDir "Collect-PreviewDiagnostics.ps1"),
        (Join-Path $diagnosticDir "README.txt")
    )) {
        Assert-PathExists $path
    }
}

function Assert-DiagnosticManifestMatchesPayload {
    param([Parameter(Mandatory = $true)][string]$MsiPath)

    $manifestPath = [IO.Path]::ChangeExtension($MsiPath, ".manifest.json")
    if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) {
        throw "Diagnostic manifest missing: $manifestPath"
    }
    $manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
    foreach ($entry in $manifest.contents) {
        $installedHash = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $installDir ($entry.path -replace '^OccluView/', ''))).Hash.ToLowerInvariant()
        if ($installedHash -ne $entry.sha256) {
            throw "Diagnostic manifest hash for $($entry.path) does not match the installed file."
        }
    }
    $packageHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $MsiPath).Hash.ToLowerInvariant()
    if ($manifest.package.sha256 -ne $packageHash) {
        throw "Diagnostic manifest package hash does not match $MsiPath."
    }
}

function Assert-DiagnosticCollectionCoversEveryRegisteredExtension {
    $localLow = Join-Path ([Environment]::GetFolderPath([Environment+SpecialFolder]::UserProfile)) "AppData\LocalLow"
    $logDirectory = Join-Path $localLow "OccluView\diagnostics"
    $eventLog = Join-Path $logDirectory "shell-events.jsonl"
    $legacyLog = Join-Path $logDirectory "preview-failures.jsonl"
    $productDirectory = Join-Path $localLow "OccluView"
    $logDirectoryExisted = Test-Path -LiteralPath $logDirectory
    $productDirectoryExisted = Test-Path -LiteralPath $productDirectory
    $createdLog = $false
    if (-not (Test-Path -LiteralPath $eventLog -PathType Leaf) -and
        -not (Test-Path -LiteralPath $legacyLog -PathType Leaf)) {
        New-Item -ItemType Directory -Path $logDirectory -Force | Out-Null
        [System.IO.File]::WriteAllText($eventLog, "")
        $createdLog = $true
    }
    $destination = Join-Path $env:TEMP ("occluview-shell-collection-" + [guid]::NewGuid().ToString("N"))
    try {
        Assert-PathAbsent "HKCU:\Software\Classes\CLSID\$shellClsid"
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $diagnosticDir "Collect-PreviewDiagnostics.ps1") -DestinationDirectory $destination
        if ($LASTEXITCODE -ne 0) {
            throw "Diagnostics collection exited with code $LASTEXITCODE."
        }
        $archive = @(Get-ChildItem -Path $destination -Filter "OccluView-shell-diagnostics-*.zip" -File)
        if ($archive.Count -ne 1) {
            throw "Expected one diagnostics archive in $destination, found $($archive.Count)."
        }
        $expanded = Join-Path $destination "expanded"
        Expand-Archive -LiteralPath $archive[0].FullName -DestinationPath $expanded -Force
        $snapshot = Join-Path $expanded "shell-registration.txt"
        Assert-PathExists $snapshot
        $content = Get-Content -LiteralPath $snapshot -Raw
        # The per-machine MSI leaves the per-user CLSID keys absent; the
        # snapshot must still name them and the run must finish with an archive.
        if (-not $content.Contains("=== HKCU : HKCU\Software\Classes\CLSID\$shellClsid")) {
            throw "Diagnostics snapshot is missing the HKCU CLSID header for $shellClsid."
        }
        if (-not $content.Contains("=== HKCU : HKCU\Software\Classes\CLSID\$previewClsid")) {
            throw "Diagnostics snapshot is missing the HKCU CLSID header for $previewClsid."
        }
        foreach ($ext in $ownedExtensions) {
            if (-not $content.Contains("SystemFileAssociations\.$ext\ShellEx")) {
                throw "Diagnostics snapshot is missing SystemFileAssociations\.$ext\ShellEx."
            }
        }
    } finally {
        Remove-Item -LiteralPath $destination -Recurse -Force -ErrorAction SilentlyContinue
        if ($createdLog) {
            Remove-Item -LiteralPath $eventLog -Force -ErrorAction SilentlyContinue
        }
        if (-not $logDirectoryExisted) {
            Remove-Item -LiteralPath $logDirectory -Force -ErrorAction SilentlyContinue
        }
        if (-not $productDirectoryExisted) {
            Remove-Item -LiteralPath $productDirectory -Force -ErrorAction SilentlyContinue
        }
    }
}

function Assert-DiagnosticCollectionLeavesNoProfileDirectories {
    $localLow = Join-Path ([Environment]::GetFolderPath([Environment+SpecialFolder]::UserProfile)) "AppData\LocalLow"
    $productDirectory = Join-Path $localLow "OccluView"
    $logDirectory = Join-Path $productDirectory "diagnostics"
    $logDirectoryExisted = Test-Path -LiteralPath $logDirectory
    $productDirectoryExisted = Test-Path -LiteralPath $productDirectory
    Assert-DiagnosticCollectionCoversEveryRegisteredExtension
    if ($logDirectoryExisted) {
        Assert-PathExists $logDirectory
    } else {
        Assert-PathAbsent $logDirectory
    }
    if ($productDirectoryExisted) {
        Assert-PathExists $productDirectory
    } else {
        Assert-PathAbsent $productDirectory
    }
}

function Assert-CollectorDoesNotReusePreexistingStagingDirectory {
    $localLow = Join-Path ([Environment]::GetFolderPath([Environment+SpecialFolder]::UserProfile)) "AppData\LocalLow"
    $productDirectory = Join-Path $localLow "OccluView"
    $logDirectory = Join-Path $productDirectory "diagnostics"
    $eventLog = Join-Path $logDirectory "shell-events.jsonl"
    $logDirectoryExisted = Test-Path -LiteralPath $logDirectory
    $productDirectoryExisted = Test-Path -LiteralPath $productDirectory
    $createdLog = $false
    if (-not (Test-Path -LiteralPath $eventLog -PathType Leaf)) {
        New-Item -ItemType Directory -Path $logDirectory -Force | Out-Null
        [System.IO.File]::WriteAllText($eventLog, "")
        $createdLog = $true
    }
    $stagingRoot = [IO.Path]::GetTempPath()
    $now = Get-Date
    $markers = @(
        foreach ($offset in -5..60) {
            $stamp = $now.AddSeconds($offset).ToString("yyyyMMdd-HHmmss")
            $directory = Join-Path $stagingRoot "occluview-shell-diagnostics-$stamp"
            $marker = Join-Path $directory "keep-$stamp.txt"
            New-Item -ItemType Directory -Path $directory -Force | Out-Null
            [System.IO.File]::WriteAllText($marker, "keep")
            $marker
        }
    )
    $destination = Join-Path $env:TEMP ("occluview-shell-staging-check-" + [guid]::NewGuid().ToString("N"))
    try {
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "diagnostics\Collect-PreviewDiagnostics.ps1") -DestinationDirectory $destination
        if ($LASTEXITCODE -ne 0) {
            throw "Diagnostics collection exited with code $LASTEXITCODE."
        }
        foreach ($marker in $markers) {
            if (-not (Test-Path -LiteralPath $marker -PathType Leaf)) {
                throw "Diagnostics collection removed the pre-existing staging path $marker."
            }
        }
    } finally {
        Remove-Item -LiteralPath $destination -Recurse -Force -ErrorAction SilentlyContinue
        foreach ($marker in $markers) {
            Remove-Item -LiteralPath (Split-Path -Parent $marker) -Recurse -Force -ErrorAction SilentlyContinue
        }
        if ($createdLog) {
            Remove-Item -LiteralPath $eventLog -Force -ErrorAction SilentlyContinue
        }
        if (-not $logDirectoryExisted) {
            Remove-Item -LiteralPath $logDirectory -Force -ErrorAction SilentlyContinue
        }
        if (-not $productDirectoryExisted) {
            Remove-Item -LiteralPath $productDirectory -Force -ErrorAction SilentlyContinue
        }
    }
}

function Find-InstalledProductCode {
    $codes = @(Find-InstalledProductCodes)
    if ($codes.Count -eq 0) {
        return $null
    }
    return $codes[0]
}

function Find-InstalledProductCodes {
    $roots = @(
        "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall",
        "HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"
    )

    $codes = @()
    foreach ($root in $roots) {
        if (-not (Test-Path $root)) {
            continue
        }
        foreach ($child in Get-ChildItem $root) {
            $displayName = $child.GetValue("DisplayName", $null)
            if (($displayName -eq $productName) -and ($child.PSChildName -match '^\{[0-9A-Fa-f-]{36}\}$')) {
                $codes += $child.PSChildName
            }
        }
    }
    return $codes
}

function Assert-OneInstalledProduct {
    $codes = @(Find-InstalledProductCodes)
    if ($codes.Count -ne 1) {
        throw "Expected exactly one installed OccluView product, found $($codes.Count): $($codes -join ', ')"
    }
    return $codes[0]
}

function Assert-NoInstalledProducts {
    $codes = @(Find-InstalledProductCodes)
    if ($codes.Count -ne 0) {
        throw "Expected OccluView MSI product registration to be gone, found $($codes.Count): $($codes -join ', ')"
    }
}

function Assert-InstalledArpMetadata {
    param([Parameter(Mandatory = $true)][string]$ProductCode)

    $uninstallKey = "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$ProductCode"
    Assert-Equals (Get-RegistryNamedValue $uninstallKey "DisplayName") $productName "ARP DisplayName"
    Assert-Equals (Get-RegistryNamedValue $uninstallKey "ARPNOREPAIR") "1" "ARP no repair"
    Assert-Equals (Get-RegistryNamedValue $uninstallKey "ARPCOMMENTS") "Advanced Mesh Repair and Mesh Editing for dental CAD scans." "ARP comments"
    Assert-Equals (Get-RegistryNamedValue $uninstallKey "ARPCONTACT") "Dental Cloud Technologies" "ARP contact"
    Assert-Equals (Get-RegistryNamedValue $uninstallKey "ARPURLINFOABOUT") "https://github.com/occlutrace/OccluView" "ARP about URL"
    Assert-Equals (Get-RegistryNamedValue $uninstallKey "ARPURLUPDATEINFO") "https://github.com/occlutrace/OccluView/releases" "ARP update URL"
    Assert-Equals (Get-RegistryNamedValue $uninstallKey "ARPHELPLINK") "https://github.com/occlutrace/OccluView/issues" "ARP help URL"
}

function Assert-InstalledExecutableStarts {
    # --version exits before graphics and window setup; this checks the installed
    # loader and entry point without a desktop.
    $process = Start-Process -FilePath $appExe -ArgumentList @("--version") -Wait -PassThru
    if ($process.ExitCode -ne 0) {
        throw "Installed OccluView executable failed its --version smoke with exit code $($process.ExitCode)."
    }
}

function Assert-InstalledPayload {
    Assert-PathExists $appExe
    Assert-PathExists $shellDll
    Assert-PathAbsent (Join-Path $installDir "occluview-cli.exe")
    Assert-PathExists (Join-Path $installDir "LICENSE")
    Assert-PathExists (Join-Path $installDir "NOTICE")
    Assert-PathExists (Join-Path $installDir "THIRD-PARTY-NOTICES.md")
    Assert-PathExists (Join-Path $installDir "THIRD-PARTY-NOTICES-NATIVE.md")
    Assert-PathExists (Join-Path $startMenuDir "$productName.lnk")
}

function Assert-InstalledRegistry {
    Assert-Equals (Get-RegistryNamedValue "HKLM:\Software\OccluTrace\OccluView" "StartMenuShortcut") "1" "StartMenuShortcut"

    Assert-Equals (Get-RegistryDefault "HKLM:\Software\Classes\CLSID\$shellClsid") "OccluView Thumbnail Provider" "CLSID friendly name"
    Assert-Equals (Get-RegistryDefault "HKLM:\Software\Classes\CLSID\$shellClsid\InprocServer32") $shellDll "CLSID InprocServer32"
    Assert-Equals (Get-RegistryNamedValue "HKLM:\Software\Classes\CLSID\$shellClsid\InprocServer32" "ThreadingModel") "Apartment" "CLSID threading model"
    Assert-Equals (Get-RegistryNamedValue $approvedShellExtensionsPath $shellClsid) "OccluView Thumbnail Provider" "approved shell extension"
    Assert-Equals (Get-RegistryDefault "HKLM:\Software\Classes\CLSID\$previewClsid") "OccluView Preview Handler" "preview CLSID friendly name"
    Assert-Equals (Get-RegistryNamedValue "HKLM:\Software\Classes\CLSID\$previewClsid" "AppID") $prevhostAppId "preview CLSID AppID"
    Assert-RegistryNamedValueAbsent "HKLM:\Software\Classes\CLSID\$previewClsid" "DisableLowILProcessIsolation" "preview low-integrity isolation override"
    Assert-Equals (Get-RegistryDefault "HKLM:\Software\Classes\CLSID\$previewClsid\InprocServer32") $shellDll "preview CLSID InprocServer32"
    Assert-Equals (Get-RegistryNamedValue "HKLM:\Software\Classes\CLSID\$previewClsid\InprocServer32" "ThreadingModel") "Apartment" "preview CLSID threading model"
    Assert-Equals (Get-RegistryNamedValue $approvedShellExtensionsPath $previewClsid) "OccluView Preview Handler" "approved preview shell extension"
    Assert-Equals (Get-RegistryNamedValue $previewHandlersPath $previewClsid) "OccluView Preview Handler" "PreviewHandlers entry"
    Assert-PathAbsent "HKLM:\Software\Classes\OccluView.Mesh"
    foreach ($legacyProgid in $legacyFormatProgIds.Values) {
        Assert-PathAbsent "HKLM:\Software\Classes\$legacyProgid"
    }
    Assert-Equals (Get-RegistryDefault $applicationsPath) $productName "Applications friendly name"
    Assert-Equals (Get-RegistryNamedValue $applicationsPath "FriendlyAppName") $productName "Applications FriendlyAppName"
    Assert-Equals (Get-RegistryDefault "$applicationsPath\shell\open\command") "`"$appExe`" `"%1`"" "Applications open command"
    Assert-Equals (Get-RegistryNamedValue "HKLM:\Software\RegisteredApplications" "OccluView") "Software\OccluTrace\OccluView\Capabilities" "RegisteredApplications entry"
    Assert-Equals (Get-RegistryNamedValue $capabilitiesPath "ApplicationName") $productName "Capabilities ApplicationName"
    Assert-Equals (Get-RegistryNamedValue $capabilitiesPath "ApplicationIcon") "$appExe,0" "Capabilities ApplicationIcon"

    foreach ($ext in $supportedExtensions) {
        $progid = $formatProgIds[$ext]
        $defaultIcon = $formatIconPath
        $friendlyName = $formatFriendlyNames[$progid]
        Assert-PathExists $formatIconPath
        Assert-Equals (Get-RegistryDefault "HKLM:\Software\Classes\$progid") $friendlyName "$progid friendly name"
        Assert-Equals (Get-RegistryNamedValue "HKLM:\Software\Classes\$progid" "ThumbnailCutoff") "1" "$progid thumbnail cutoff"
        Assert-Equals (Get-RegistryNamedValue "HKLM:\Software\Classes\$progid" "TypeOverlay") "" "$progid thumbnail overlay"
        Assert-Equals (Get-RegistryDefault "HKLM:\Software\Classes\$progid\DefaultIcon") $defaultIcon "$progid default icon"
        Assert-Equals (Get-RegistryDefault "HKLM:\Software\Classes\$progid\ShellEx\$thumbnailCategory") $shellClsid "$progid thumbnail provider"
        Assert-Equals (Get-RegistryDefault "HKLM:\Software\Classes\$progid\ShellEx\$previewCategory") $previewClsid "$progid preview handler"
        Assert-Equals (Get-RegistryDefault "HKLM:\Software\Classes\$progid\shell\open\command") "`"$appExe`" `"%1`"" "$progid open command"
        if ($ownedExtensions -contains $ext) {
            Assert-Equals (Get-RegistryDefault "HKLM:\Software\Classes\.$ext") $progid ".$ext extension ProgID"
            Assert-Equals (Get-RegistryNamedValue "HKLM:\Software\Classes\.$ext" "ThumbnailCutoff") "1" ".$ext extension thumbnail cutoff"
            Assert-Equals (Get-RegistryNamedValue "HKLM:\Software\Classes\.$ext" "TypeOverlay") "" ".$ext extension thumbnail overlay"
            Assert-Equals (Get-RegistryDefault "HKLM:\Software\Classes\.$ext\DefaultIcon") $defaultIcon ".$ext extension default icon"
            Assert-Equals (Get-RegistryDefault "HKLM:\Software\Classes\.$ext\ShellEx\$thumbnailCategory") $shellClsid ".$ext thumbnail provider"
            Assert-Equals (Get-RegistryDefault "HKLM:\Software\Classes\.$ext\ShellEx\$previewCategory") $previewClsid ".$ext preview handler"
            Assert-Equals (Get-RegistryDefault "$systemFileAssociationsPath\.$ext\ShellEx\$thumbnailCategory") $shellClsid "SystemFileAssociations .$ext thumbnail provider"
            Assert-Equals (Get-RegistryDefault "$systemFileAssociationsPath\.$ext\ShellEx\$previewCategory") $previewClsid "SystemFileAssociations .$ext preview handler"
            $editKey = "$systemFileAssociationsPath\.$ext\shell\OccluView.Edit"
            Assert-Equals (Get-RegistryDefault $editKey) "Edit in OccluView" "SystemFileAssociations .$ext edit verb"
            Assert-Equals (Get-RegistryDefault "$editKey\command") "`"$appExe`" `"%1`"" "SystemFileAssociations .$ext edit command"
        } elseif ($offeredOnlyExtensions -contains $ext) {
            # Offered-only extensions must stay unclaimed on a fresh install.
            Assert-RegistryDefaultNotEquals "HKLM:\Software\Classes\.$ext" $progid ".$ext extension ProgID"
            Assert-RegistryDefaultNotEquals "HKLM:\Software\Classes\.$ext\DefaultIcon" $defaultIcon ".$ext extension default icon"
            Assert-RegistryDefaultNotEquals "HKLM:\Software\Classes\.$ext\ShellEx\$thumbnailCategory" $shellClsid ".$ext thumbnail provider"
            Assert-RegistryDefaultNotEquals "HKLM:\Software\Classes\.$ext\ShellEx\$previewCategory" $previewClsid ".$ext preview handler"
            Assert-RegistryDefaultNotEquals "$systemFileAssociationsPath\.$ext\ShellEx\$thumbnailCategory" $shellClsid "SystemFileAssociations .$ext thumbnail provider"
            Assert-RegistryDefaultNotEquals "$systemFileAssociationsPath\.$ext\ShellEx\$previewCategory" $previewClsid "SystemFileAssociations .$ext preview handler"
        } else {
            throw "Extension .$ext is in neither the owned nor the offered-only list."
        }
        # OpenWith entries are offered for every supported extension.
        Assert-Equals (Get-RegistryNamedValue "HKLM:\Software\Classes\.$ext\OpenWithProgids" $progid) "" ".$ext OpenWithProgids"
        Assert-Equals (Get-RegistryDefault "HKLM:\Software\Classes\.$ext\OpenWithList\occluview.exe") "" ".$ext OpenWithList"
        Assert-Equals (Get-RegistryNamedValue "$applicationsPath\SupportedTypes" ".$ext") "" ".$ext Applications SupportedTypes"
        Assert-Equals (Get-RegistryNamedValue $fileAssociationsPath ".$ext") $progid ".$ext Capabilities FileAssociations"
    }

    foreach ($ext in $deferredExtensions) {
        Assert-RegistryDefaultNotEquals "HKLM:\Software\Classes\.$ext\ShellEx\$thumbnailCategory" $shellClsid ".$ext thumbnail provider"
        Assert-RegistryDefaultNotEquals "HKLM:\Software\Classes\.$ext\ShellEx\$previewCategory" $previewClsid ".$ext preview handler"
        $openWithPath = "HKLM:\Software\Classes\.$ext\OpenWithProgids"
        if (Test-Path $openWithPath) {
            foreach ($progid in $formatProgIds.Values) {
                $value = Get-RegistryNamedValue $openWithPath $progid
                if ($null -ne $value) {
                    throw "Deferred extension .$ext must not register $progid in OpenWithProgids."
                }
            }
        }
    }
}

function Assert-LegacyPreviewHostRegistration {
    # Legacy MSI migration must keep the generic Prevhost AppID.
    Assert-Equals (Get-RegistryNamedValue "HKLM:\Software\Classes\CLSID\$previewClsid" "AppID") $prevhostAppId "legacy preview CLSID AppID"
}

# A second preview smoke in the same session must reuse the compiled type.
function Assert-PreviewSmokeReentry {
    $output = & (Join-Path $PSScriptRoot "test-preview-handler.ps1") -PreviewClsid $previewClsid 6>&1 | Out-String
    if ($output -notmatch "Preview smoke:") {
        throw "Second preview smoke in one session produced no 'Preview smoke:' line."
    }
}

# A generated preview sample must be removed with its temporary directory.
function Assert-PreviewSmokeCleansTemporarySample {
    $before = @(Get-ChildItem -LiteralPath $env:TEMP -Filter "occluview-preview-smoke*" | ForEach-Object { $_.FullName })
    & (Join-Path $PSScriptRoot "test-preview-handler.ps1") -PreviewClsid $previewClsid
    $after = @(Get-ChildItem -LiteralPath $env:TEMP -Filter "occluview-preview-smoke*" | ForEach-Object { $_.FullName })
    $left = @($after | Where-Object { $before -notcontains $_ })
    if ($left.Count -ne 0) {
        throw "Preview smoke left temporary entries under `$env:TEMP`: $($left -join ', ')"
    }
}

# An invalid dimension must fail without leaving a temporary sample behind.
function Assert-PreviewSmokeRejectsInvalidDimensionsWithoutTemporarySample {
    $before = @(Get-ChildItem -LiteralPath $env:TEMP -Filter "occluview-preview-smoke*" | ForEach-Object { $_.FullName })
    $threw = $false
    try {
        & (Join-Path $PSScriptRoot "test-preview-handler.ps1") -Width 10
    } catch {
        $threw = $true
    }
    if (-not $threw) {
        throw "Preview smoke accepted a width below 64 px."
    }
    $after = @(Get-ChildItem -LiteralPath $env:TEMP -Filter "occluview-preview-smoke*" | ForEach-Object { $_.FullName })
    $left = @($after | Where-Object { $before -notcontains $_ })
    if ($left.Count -ne 0) {
        throw "Rejected preview smoke left temporary entries under `$env:TEMP`: $($left -join ', ')"
    }
}

# A second thumbnail smoke in the same session must reuse the compiled type.
function Assert-ThumbnailSmokeReentry {
    $output = & (Join-Path $PSScriptRoot "test-thumbnail-provider.ps1") 6>&1 | Out-String
    if ($output -notmatch "corrupt stream placeholder") {
        throw "Second thumbnail smoke in one session reported no corrupt stream placeholder."
    }
}

function Assert-UninstalledRegistry {
    Assert-PathAbsent $installDir
    Assert-PathAbsent $startMenuDir
    Assert-PathAbsent "HKLM:\Software\Classes\CLSID\$shellClsid"
    Assert-PathAbsent "HKLM:\Software\Classes\CLSID\$previewClsid"
    Assert-PathAbsent "HKLM:\Software\Classes\OccluView.Mesh"
    foreach ($legacyProgid in $legacyFormatProgIds.Values) {
        Assert-PathAbsent "HKLM:\Software\Classes\$legacyProgid"
    }
    foreach ($progid in $formatProgIds.Values) {
        Assert-PathAbsent "HKLM:\Software\Classes\$progid"
    }
    Assert-PathAbsent $formatIconPath
    Assert-PathAbsent $applicationsPath
    Assert-RegistryNamedValueAbsent $approvedShellExtensionsPath $shellClsid "approved shell extension"
    Assert-RegistryNamedValueAbsent $approvedShellExtensionsPath $previewClsid "approved preview shell extension"
    Assert-RegistryNamedValueAbsent $previewHandlersPath $previewClsid "PreviewHandlers entry"
    Assert-RegistryNamedValueAbsent "HKLM:\Software\RegisteredApplications" "OccluView" "RegisteredApplications entry"
    Assert-PathAbsent "HKLM:\Software\OccluTrace\OccluView"

    foreach ($ext in $supportedExtensions) {
        $progid = $formatProgIds[$ext]
        Assert-RegistryDefaultNotEquals "HKLM:\Software\Classes\.$ext\ShellEx\$thumbnailCategory" $shellClsid ".$ext thumbnail provider"
        Assert-RegistryDefaultNotEquals "HKLM:\Software\Classes\.$ext\ShellEx\$previewCategory" $previewClsid ".$ext preview handler"
        Assert-RegistryDefaultNotEquals "$systemFileAssociationsPath\.$ext\ShellEx\$thumbnailCategory" $shellClsid "SystemFileAssociations .$ext thumbnail provider"
        Assert-RegistryDefaultNotEquals "$systemFileAssociationsPath\.$ext\ShellEx\$previewCategory" $previewClsid "SystemFileAssociations .$ext preview handler"
        Assert-PathAbsent "$systemFileAssociationsPath\.$ext\shell\OccluView.Edit"
        Assert-RegistryNamedValueAbsent "HKLM:\Software\Classes\.$ext" "ThumbnailCutoff" ".$ext thumbnail cutoff"
        Assert-RegistryNamedValueAbsent "HKLM:\Software\Classes\.$ext" "TypeOverlay" ".$ext thumbnail overlay"
        Assert-RegistryDefaultNotEquals "HKLM:\Software\Classes\.$ext" $progid ".$ext extension ProgID"
        Assert-RegistryDefaultNotEquals "HKLM:\Software\Classes\.$ext\DefaultIcon" $formatIconPath ".$ext extension default icon"
        $openWithPath = "HKLM:\Software\Classes\.$ext\OpenWithProgids"
        if (Test-Path $openWithPath) {
            $value = Get-RegistryNamedValue $openWithPath $progid
            if ($null -ne $value) {
                throw "Uninstall left $progid under .$ext OpenWithProgids."
            }
        }
        Assert-PathAbsent "HKLM:\Software\Classes\.$ext\OpenWithList\occluview.exe"
    }
}

$resolvedMsi = Resolve-MsiPath $MsiPath
$resolvedLegacyUpgradeMsi = if ([string]::IsNullOrWhiteSpace($LegacyUpgradeMsiPath)) {
    ""
} else {
    (Resolve-Path $LegacyUpgradeMsiPath).Path
}
$resolvedUpgradeMsi = if ([string]::IsNullOrWhiteSpace($UpgradeMsiPath)) {
    ""
} else {
    (Resolve-Path $UpgradeMsiPath).Path
}
$resolvedDowngradeMsi = if ([string]::IsNullOrWhiteSpace($DowngradeMsiPath)) {
    ""
} else {
    (Resolve-Path $DowngradeMsiPath).Path
}
$msiLogDir = Join-Path $env:TEMP ("occluview-msi-smoke-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $msiLogDir -Force | Out-Null
$installLog = Join-Path $msiLogDir "install.log"
$legacyInstallLog = Join-Path $msiLogDir "legacy-install.log"
$upgradeLog = Join-Path $msiLogDir "upgrade.log"
$downgradeLog = Join-Path $msiLogDir "downgrade.log"
$uninstallLog = Join-Path $msiLogDir "uninstall.log"
$diagnosticSwitchBefore = if ($Diagnostic) { Get-DiagnosticSwitchState } else { $null }
$msiLogMarker = New-MsiLogPathMarker
$legacyProductCode = $null
try {
    Assert-CollectorDoesNotReusePreexistingStagingDirectory
    if (-not [string]::IsNullOrWhiteSpace($resolvedLegacyUpgradeMsi)) {
        Write-Host "Installing pinned legacy MSI: $resolvedLegacyUpgradeMsi"
        Invoke-MsiExec -Arguments "/i `"$resolvedLegacyUpgradeMsi`" /qn /norestart" -LogPath $legacyInstallLog
        Assert-LegacyPreviewHostRegistration
        foreach ($legacyProgid in $legacyFormatProgIds.Values) { Assert-PathExists "HKLM:\Software\Classes\$legacyProgid" }
        $legacyProductCode = Assert-OneInstalledProduct
        Write-Host "Migrating pinned legacy MSI: $resolvedLegacyUpgradeMsi -> $resolvedMsi"
    } else {
        Write-Host "Installing MSI: $resolvedMsi"
    }
    Invoke-MsiExec -Arguments "/i `"$resolvedMsi`" /qn /norestart" -LogPath $installLog
    Assert-InstalledPayload
    Assert-InstalledRegistry
    Assert-InstalledExecutableStarts
    if ($Diagnostic) {
        Assert-DiagnosticPayload
        Assert-DiagnosticSwitchUnchanged $diagnosticSwitchBefore
        Assert-DiagnosticCollectionLeavesNoProfileDirectories
        Assert-DiagnosticManifestMatchesPayload $resolvedMsi
    } else {
        Assert-PathAbsent $diagnosticDir
    }
    & (Join-Path $PSScriptRoot "test-thumbnail-provider.ps1")
    Assert-PreviewSmokeCleansTemporarySample
    Assert-PreviewSmokeRejectsInvalidDimensionsWithoutTemporarySample
    Assert-PreviewSmokeReentry
    $productCode = Assert-OneInstalledProduct
    Assert-InstalledArpMetadata $productCode
    if ($null -ne $legacyProductCode -and $productCode -eq $legacyProductCode) {
        throw "Legacy MSI upgrade kept product code $productCode instead of completing a major upgrade."
    }

    if (-not [string]::IsNullOrWhiteSpace($resolvedUpgradeMsi)) {
        Write-Host "Upgrading MSI: $resolvedUpgradeMsi"
        $previousProductCode = $productCode
        $previewHolder = Start-ActivePreviewHost
        try {
            Assert-ActivePreviewHost $previewHolder
            Invoke-MsiExec -Arguments "/i `"$resolvedUpgradeMsi`" /qn /norestart" -LogPath $upgradeLog
            Assert-ActivePreviewHost $previewHolder
        } finally {
            Stop-ActivePreviewHost $previewHolder
        }
        Assert-InstalledPayload
        Assert-InstalledRegistry
        Assert-InstalledExecutableStarts
        Assert-ThumbnailSmokeReentry
        & (Join-Path $PSScriptRoot "test-preview-handler.ps1") -PreviewClsid $previewClsid
        $productCode = Assert-OneInstalledProduct
        Assert-InstalledArpMetadata $productCode
        if ($productCode -eq $previousProductCode) {
            throw "Major upgrade kept product code $productCode instead of replacing the prior product."
        }
    }

    if (-not [string]::IsNullOrWhiteSpace($resolvedDowngradeMsi)) {
        Write-Host "Attempting blocked downgrade MSI: $resolvedDowngradeMsi"
        $productCodeBeforeDowngrade = $productCode
        Invoke-MsiExecExpectFailure -Arguments "/i `"$resolvedDowngradeMsi`" /qn /norestart" -LogPath $downgradeLog
        Assert-InstalledPayload
        Assert-InstalledRegistry
        $productCode = Assert-OneInstalledProduct
        if ($productCode -ne $productCodeBeforeDowngrade) {
            throw "Blocked downgrade replaced product code $productCodeBeforeDowngrade with $productCode."
        }
    }

    Write-Host "Uninstalling MSI product: $productCode"
    Invoke-MsiExec -Arguments "/x `"$productCode`" /qn /norestart" -LogPath $uninstallLog
    Assert-UninstalledRegistry
    if ($Diagnostic) {
        Assert-DiagnosticSwitchUnchanged $diagnosticSwitchBefore
    }
    Assert-NoInstalledProducts
} catch {
    $productCode = Find-InstalledProductCode
    if ($null -ne $productCode) {
        Write-Warning "Smoke failed; attempting cleanup uninstall for $productCode"
        Start-Process -FilePath "msiexec.exe" -ArgumentList "/x `"$productCode`" /qn /norestart" -Wait | Out-Null
    }
    Write-Warning "MSI logs: $msiLogDir"
    Remove-MsiLogPathMarker $msiLogMarker
    throw
}

Assert-MsiLogsNeverUseAPredictableTempPath $msiLogMarker
Write-Host "MSI lifecycle smoke passed."
Remove-Item -LiteralPath $msiLogDir -Recurse -Force -ErrorAction SilentlyContinue
