# Run CPUI offscreen tests by default. Keep the existing Codex Stop entry point.
[CmdletBinding()]
param([switch]$StopHook)

$ErrorActionPreference = 'Stop'
if ($StopHook) {
    & "$PSScriptRoot/test-local.ps1" -StopHook
    return
}

$previousUpdate = $env:CPUI_UPDATE_SNAPSHOTS
$env:CPUI_UPDATE_SNAPSHOTS = '0'
Push-Location -LiteralPath "$PSScriptRoot/.."
try {
    Write-Output 'Glint: running offscreen GUI checks.'
    cargo test --locked -p glint-ui --all-targets --no-fail-fast
    if ($LASTEXITCODE) { throw 'Glint GUI tests failed.' }
} finally {
    Pop-Location
    $env:CPUI_UPDATE_SNAPSHOTS = $previousUpdate
}
