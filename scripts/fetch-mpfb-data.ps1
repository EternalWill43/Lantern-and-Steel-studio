<#
.SYNOPSIS
Download the pinned MPFB 2.0.18 Blender extension and unpack only its data/ tree.
.DESCRIPTION
PowerShell version of fetch-mpfb-data.sh, for Windows PowerShell 5.1 or PowerShell 7.
The extension itself is GPL-3.0-or-later; it is fetched at setup time and is not
redistributed by this repository.
.EXAMPLE
powershell -ExecutionPolicy Bypass -File scripts\fetch-mpfb-data.ps1
#>
param([string]$Destination)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue' # the progress bar slows 5.1 downloads badly

$root = Split-Path -Parent $PSScriptRoot
if (-not $Destination) { $Destination = Join-Path $root '.vendor/mpfb' }
$Destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Destination)
$data = Join-Path $Destination 'data'
$manifest = Join-Path $root 'docs/asset-restoration-manifests/mpfb-data.sha256'
$sha = 'c075b3e9b94b8e5556a5f03f4653602d02ea306de08126e8f55ed6dee28a2dad'
$url = "https://extensions.blender.org/download/sha256:$sha/add-on-mpfb-v2.0.18.zip?repository=%2Fapi%2Fv1%2Fextensions%2F&blender_version_min=4.2.0"

# Lists the manifest entries that are missing or differ below $dir.
function Get-BadFile([string]$dir) {
    foreach ($line in [IO.File]::ReadAllLines($manifest)) {
        if (-not $line.Trim()) { continue }
        $hash, $name = $line.Trim() -split '\s+', 2
        $file = Join-Path $dir $name
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { "missing: $name" }
        elseif ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $hash) { "differs: $name" }
    }
}

if (Test-Path -LiteralPath $data) {
    $bad = @(Get-BadFile $data)
    if ($bad.Count) {
        $bad | Select-Object -First 10 | Write-Host
        throw "$data is incomplete or modified. Delete it and run this script again."
    }
    Write-Host "MPFB data already present and verified: $data"
    exit 0
}

# Work beside the destination so the final move is a rename.
$tmp = Join-Path $Destination ('.fetch.' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force -Path $tmp | Out-Null
try {
    $zip = Join-Path $tmp 'mpfb.zip'
    Write-Host 'Downloading MPFB 2.0.18 (about 46 MB)...'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing
    $actual = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash
    if ($actual -ne $sha) { throw "Checksum mismatch: expected $sha, got $actual" }

    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $unpacked = Join-Path $tmp 'unpacked'
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $unpacked)
    $bad = @(Get-BadFile (Join-Path $unpacked 'data'))
    if ($bad.Count) {
        $bad | Select-Object -First 10 | Write-Host
        throw "Unpacked data does not match $manifest"
    }
    Move-Item -LiteralPath (Join-Path $unpacked 'data') -Destination $data
} finally {
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
Write-Host "MPFB data ready and verified: $data"
Write-Host "Set `$env:CHARACTER_STUDIO_MPFB_DATA = '$data' or use scripts\run-studio.ps1."
