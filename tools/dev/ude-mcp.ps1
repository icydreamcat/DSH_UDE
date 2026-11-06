# Portable UDE MCP launcher.
# Resolves workspace paths from this clone's location; no user-specific paths.
[CmdletBinding()]
param(
    [string]$Workspace = ''
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$repoParent = Split-Path -Parent $repo

if ([string]::IsNullOrWhiteSpace($Workspace)) {
    if (-not [string]::IsNullOrWhiteSpace($env:UDE_WORKSPACE)) {
        $Workspace = $env:UDE_WORKSPACE
    } elseif (Test-Path -LiteralPath (Join-Path $repoParent 'output')) {
        $Workspace = $repoParent
    } else {
        $Workspace = $repo
    }
}
$Workspace = [System.IO.Path]::GetFullPath($Workspace)
$env:UDE_WORKSPACE = $Workspace

if ([string]::IsNullOrWhiteSpace($env:FFMPEG_PATH)) {
    foreach ($candidate in @(
        (Join-Path $Workspace 'tools/bin/ffmpeg.exe'),
        (Join-Path $repo 'tools/bin/ffmpeg.exe'),
        (Join-Path $repoParent 'tools/bin/ffmpeg.exe')
    )) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            $env:FFMPEG_PATH = $candidate
            break
        }
    }
}

if ([string]::IsNullOrWhiteSpace($env:UDE_VULKAN_DLL)) {
    foreach ($candidate in @(
        (Join-Path $Workspace 'experiments/vulkan-3d/target/release/ude_vulkan_3d.dll'),
        (Join-Path $repo 'experiments/vulkan-3d/target/release/ude_vulkan_3d.dll')
    )) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            $env:UDE_VULKAN_DLL = $candidate
            break
        }
    }
}

$binary = $null
foreach ($candidate in @(
    (Join-Path $repo 'engine/target/release/ude.exe'),
    (Join-Path $repo 'engine/target/debug/ude.exe'),
    (Join-Path $Workspace 'tools/bin/ude.exe')
)) {
    if (Test-Path -LiteralPath $candidate -PathType Leaf) {
        $binary = $candidate
        break
    }
}
if (-not $binary) {
    throw 'UDE binary not found. Run: cargo build --release -p ude-cli'
}

& $binary mcp --stdio
exit $LASTEXITCODE
