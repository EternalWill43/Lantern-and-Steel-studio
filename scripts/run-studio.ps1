<#
.SYNOPSIS
Build and launch the consolidated Studio locally.
.DESCRIPTION
PowerShell version of run-studio.sh, for Windows PowerShell 5.1 or PowerShell 7.
.EXAMPLE
powershell -ExecutionPolicy Bypass -File scripts\run-studio.ps1 127.0.0.1:8787
#>
param([string]$Listen = '127.0.0.1:8787')
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$assets = $env:CHARACTER_STUDIO_MPFB_DATA
if (-not $assets) { $assets = Join-Path $root '.vendor/mpfb/data' }
$assets = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($assets)
if (-not (Test-Path -LiteralPath (Join-Path $assets '3dobjs/base.obj'))) {
    throw "Missing MPFB data at $assets. Run scripts\fetch-mpfb-data.ps1, or set CHARACTER_STUDIO_MPFB_DATA."
}

Push-Location -LiteralPath $root
try {
    # Everything the Studio saves goes to art/lab/character-studio/out/, its default,
    # which Git ignores. A new store starts with a copy of the tracked CS-07 Watch
    # clips; delete the store folder to get them back.
    $samples = 'art/preview/character-studio/cs07/motion'
    $store = 'art/lab/character-studio/out'
    function Initialize-Store([string]$dir, [string]$suffix) {
        if (Test-Path -LiteralPath $dir) { return }
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        Get-ChildItem -LiteralPath $samples -File | Where-Object { $_.Name.EndsWith($suffix) } |
            Copy-Item -Destination $dir
    }
    if (-not $env:CHARACTER_STUDIO_ANIMATION_DIR) {
        Initialize-Store "$store/imported_animations" '.json.gz'
        if (-not $env:CHARACTER_STUDIO_AUTHORED_DIR) { Initialize-Store "$store/authored_clips" '.json' }
    }
    cargo run --release --locked -p character-studio --bin character-studio -- --asset-dir $assets --listen $Listen
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
