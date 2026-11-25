param(
  [int]$Attempts = 2
)

$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location (Join-Path $root 'engine')

for ($attempt = 1; $attempt -le $Attempts; $attempt++) {
  Write-Host "release build attempt $attempt/$Attempts"
  & cargo build --release --offline -p ude-cli
  if ($LASTEXITCODE -eq 0) {
    Write-Host 'release build OK'
    exit 0
  }
  Write-Host "attempt $attempt failed with exit $LASTEXITCODE; retrying"
  Start-Sleep -Seconds 3
}

Write-Error "release build failed after $Attempts attempts"
exit 1
