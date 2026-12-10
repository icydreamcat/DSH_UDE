# Architecture guard for UDE. Read-only; exits non-zero on a structural violation.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$engine = Join-Path $root 'engine'
$fail = @()

# 1. Tool layer must not write Document/Session directly.
$toolFiles = Get-ChildItem (Join-Path $engine 'crates/ude-mcp/src/tools') -Filter *.rs
foreach ($file in $toolFiles) {
    $text = Get-Content -Raw $file.FullName
    if ($text -match 'require_doc_mut') { $fail += "direct document write: $($file.Name)" }
    if ($text -match 'session\.doc\s*=') { $fail += "direct session.doc assignment: $($file.Name)" }
}

# 2. Production source files stay below the agreed size budget.
$sources = Get-ChildItem (Join-Path $engine 'crates') -Recurse -Filter *.rs |
    Where-Object { $_.FullName -notmatch '[/\\]target[/\\]' -and $_.FullName -notmatch '[/\\]tests\.rs$' }
foreach ($file in $sources) {
    $lines = (Get-Content $file.FullName).Count
    if ($lines -gt 3000) { $fail += "file over 3000 lines: $($file.FullName.Substring($engine.Length + 1)) ($lines)" }
}

# 3. MCP modules must use explicit imports, not crate globs.
$mcpFiles = Get-ChildItem (Join-Path $engine 'crates/ude-mcp/src') -Filter *.rs -Recurse
foreach ($file in $mcpFiles) {
    $text = Get-Content -Raw $file.FullName
    if ($text -match '(?m)^use crate::\*;') { $fail += "glob import: $($file.Name)" }
}

# 4. MCP must not expose or receive raw Session, and EngineService must not Deref it.
$mcpSources = Get-ChildItem (Join-Path $engine 'crates/ude-mcp/src') -Filter *.rs -Recurse
foreach ($file in $mcpSources) {
    $text = Get-Content -Raw $file.FullName
    if ($text -cmatch '&mut Session\b') { $fail += "raw &mut Session in mcp: $($file.Name)" }
    if ($text -cmatch '(?<![\.])&Session\b') { $fail += "raw &Session in mcp: $($file.Name)" }
    if ($text -cmatch 'Session::new\(|Session::with_workspace\(') { $fail += "mcp constructs Session: $($file.Name)" }
    if ($text -cmatch '\.session\(\)') { $fail += "mcp reaches EngineService.session(): $($file.Name)" }
}
$serviceCommand = Get-Content -Raw (Join-Path $engine 'crates/ude-service/src/command.rs')
if ($serviceCommand -match 'Deref for EngineService|DerefMut for EngineService') { $fail += 'EngineService exposes Deref to Session' }
if ($serviceCommand -match 'pub\s+fn\s+(doc_mut|require_doc_mut|set_doc)\b') {
    $fail += 'EngineService reintroduced a raw document write port'
}
foreach ($file in $mcpSources) {
    $text = Get-Content -Raw $file.FullName
    if ($text -match '\.(doc_mut|set_doc|require_doc_mut)\(') {
        $fail += "mcp uses raw document write port: $($file.Name)"
    }
}

# 5. Dependency direction: adapters must not depend on renderer crates.
$mcpToml = Get-Content -Raw (Join-Path $engine 'crates/ude-mcp/Cargo.toml')
if ($mcpToml -match 'ude-gpu') { $fail += 'ude-mcp depends on ude-gpu' }

# 6. Dependency direction: ude-service must not depend on ude-mcp.
$serviceToml = Get-Content -Raw (Join-Path $engine 'crates/ude-service/Cargo.toml')
if ($serviceToml -match 'ude-mcp') { $fail += 'ude-service depends on ude-mcp' }

# 7. The migrated command facade must not be redefined in mcp.
foreach ($file in $mcpFiles) {
    $text = Get-Content -Raw $file.FullName
    if ($text -match 'pub struct EngineService') { $fail += "EngineService redefined in mcp: $($file.Name)" }
}

# 7. Duplicate blocks may not increase over the recorded baseline.
$dupeScript = Join-Path $root 'tools/dev/check-duplication.py'
if (Test-Path $dupeScript) {
    $python = Get-Command python -ErrorAction SilentlyContinue
    if ($python) {
        $dupe = & $python.Source $dupeScript --json | ConvertFrom-Json
        $redundant = [int]$dupe.redundant_occurrences
        if ($redundant -gt 1105) { $fail += "duplicate blocks over baseline: $redundant > 1105" }
    }
}

if ($fail.Count -gt 0) {
    $fail | ForEach-Object { Write-Error $_ }
    exit 1
}
Write-Output "architecture guard OK: $($toolFiles.Count) tool files, $($sources.Count) sources"
