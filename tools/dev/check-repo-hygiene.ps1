#!/usr/bin/env pwsh
<#
.SYNOPSIS
  UDE 仓库卫生检查：本机路径、密钥、生成数据、过大文件、禁止扩展名。

.DESCRIPTION
  只检查 git tracked 文件；工作区（UDE_WORKSPACE）不在检查范围。
  退出码：0 = 通过；1 = 有违规。

.PARAMETER MaxFileMiB
  单文件大小上限，默认 1 MiB。

.EXAMPLE
  pwsh tools/dev/check-repo-hygiene.ps1
#>
[CmdletBinding()]
param(
    [int]$MaxFileMiB = 1
)

$ErrorActionPreference = 'Stop'

$root = (git rev-parse --show-toplevel).Trim()
if ([string]::IsNullOrWhiteSpace($root)) {
    throw 'not inside a git repository'
}
Set-Location -LiteralPath $root

$binaryExt = @(
    '.png', '.jpg', '.jpeg', '.webp', '.gif', '.bmp', '.ico',
    '.psd', '.psb', '.tif', '.tiff', '.exr', '.dng',
    '.mp4', '.webm', '.mov', '.mkv', '.avi',
    '.wav', '.flac', '.mp3', '.ogg',
    '.zip', '.gz', '.7z', '.pdf',
    '.ttf', '.otf', '.woff', '.woff2',
    '.exe', '.dll', '.pdb', '.so', '.dylib'
)

$forbiddenExt = @(
    '.psd', '.psb', '.mp4', '.webm', '.mov', '.mkv', '.avi',
    '.exr', '.dng', '.tif', '.tiff',
    '.wav', '.flac', '.mp3',
    '.exe', '.dll', '.pdb', '.so', '.dylib'
)

$forbiddenDirs = @(
    'target/', '.venv/', 'node_modules/', '.cache/',
    'output/', 'projects/', 'research/', 'renders/', 'out/', 'experiments/'
)

$violations = [System.Collections.Generic.List[string]]::new()
$files = @(git ls-files)
$maxBytes = [int64]$MaxFileMiB * 1MB

foreach ($rel in $files) {
    $full = Join-Path $root $rel
    if (-not (Test-Path -LiteralPath $full -PathType Leaf)) { continue }

    $item = Get-Item -LiteralPath $full
    if ($item.Length -gt $maxBytes) {
        $violations.Add("${rel}: file is $([math]::Round($item.Length / 1MB, 2)) MiB (> ${MaxFileMiB} MiB)")
    }

    $normalized = $rel -replace '\\', '/'
    foreach ($dir in $forbiddenDirs) {
        if ($normalized.StartsWith($dir, [System.StringComparison]::OrdinalIgnoreCase)) {
            $violations.Add("${rel}: forbidden directory (generated output/dependency)")
        }
    }
    if ($normalized -match '(^|/)(target|node_modules|\.venv)/') {
        $violations.Add("${rel}: build/dependency directory must live in workspace/output/build")
    }
    if ($normalized -eq 'tools/bin/.gitkeep') {
        # allowed placeholder
    } elseif ($normalized.StartsWith('tools/bin/', [System.StringComparison]::OrdinalIgnoreCase)) {
        $violations.Add("${rel}: binary under tools/bin (use UDE_WORKSPACE/tools/bin)")
    }
    if ($normalized -match '(^|/)\.env(\.|$)' -and $normalized -notmatch '\.env\.example$') {
        $violations.Add("${rel}: environment/secret file")
    }

    $ext = [System.IO.Path]::GetExtension($rel).ToLowerInvariant()
    if ($forbiddenExt -contains $ext) {
        $violations.Add("${rel}: forbidden generated/media extension ($ext)")
    }
    if ($binaryExt -contains $ext) { continue }

    $text = Get-Content -LiteralPath $full -Raw -ErrorAction SilentlyContinue
    if ($null -eq $text) { continue }
    $lines = $text -split "`n"
    for ($i = 0; $i -lt $lines.Count; $i++) {
        $line = $lines[$i]
        $lineNo = $i + 1

        if ($line -match '(?<![A-Za-z])[A-Za-z]:[\\/]') {
            $violations.Add("${rel}:${lineNo}: absolute Windows path")
        }
        $localPattern = '(?i)(' + '/c/' + 'Users/' + '|' + '\\' + 'Users' + '\\' + '|(?<![A-Za-z0-9_])/' + 'Users/[A-Za-z0-9._-]+/|(?<![A-Za-z0-9_])/' + 'home/[A-Za-z0-9._-]+/|App' + 'Data[\\/])'
        if ($line -match $localPattern) {
            $violations.Add("${rel}:${lineNo}: local user/home path")
        }
        if ($line -match '(?i)\b(DESKTOP|LAPTOP)-[A-Z0-9-]{3,}') {
            $violations.Add("${rel}:${lineNo}: machine-name pattern")
        }
        $credPattern = '(?i)(' + 'ghp' + '_[A-Za-z0-9]{20,}|' + 'gho' + '_[A-Za-z0-9]{20,}|' + 'github_pat' + '_[A-Za-z0-9_]{20,}|' + 'AKIA' + '[0-9A-Z]{16}|' + 'AI' + 'za[0-9A-Za-z\-_]{30,}|(?<![A-Za-z0-9_-])' + 'sk' + '-[A-Za-z0-9]{20,}|' + 'xo' + 'x[baprs]-[0-9A-Za-z-]{10,}|-----BEGIN [A-Z ]*PRIVATE KEY-----)'
        if ($line -match $credPattern) {
            $violations.Add("${rel}:${lineNo}: possible credential/private key")
        }
    }
}

Write-Host "repo hygiene: $($files.Count) tracked file(s), max $MaxFileMiB MiB/file"
if ($violations.Count -eq 0) {
    Write-Host 'OK: no local paths, credentials, generated data, or oversized files found.' -ForegroundColor Green
    exit 0
}

Write-Host "FAIL: $($violations.Count) violation(s)" -ForegroundColor Red
$violations | ForEach-Object { Write-Host "  - $_" -ForegroundColor Yellow }
Write-Host ''
Write-Host 'Fix the files (or add a justified .gitignore rule); do not bypass with --no-verify.'
exit 1
