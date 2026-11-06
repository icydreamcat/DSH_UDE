# One-time portable setup for a fresh clone.
# Creates workspace directories and prints the MCP command to register.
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

foreach ($directory in @('output', 'output/cache', 'output/assets', 'output/projects', 'output/renders')) {
    New-Item -ItemType Directory -Force -Path (Join-Path $Workspace $directory) | Out-Null
}

$launcher = Join-Path $repo 'tools/dev/ude-mcp.cmd'
Write-Host "UDE workspace: $Workspace"
Write-Host 'Register this MCP server in DSH (command + args):'
Write-Host ''
Write-Host ('  command: {0}' -f $launcher)
Write-Host ('  args:    (none)')
Write-Host ''
Write-Host 'Or run it directly:'
Write-Host ('  {0}' -f $launcher)
