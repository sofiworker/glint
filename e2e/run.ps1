# Build the real app. Cargo reports its path even when the build directory is overridden.
[CmdletBinding()]
param([string]$TargetDir, [switch]$Release)

$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT' -or -not [Environment]::UserInteractive -or
    [Diagnostics.Process]::GetCurrentProcess().SessionId -eq 0) {
    throw 'Glint desktop E2E requires an interactive Windows desktop.'
}

Push-Location -LiteralPath "$PSScriptRoot/.."
try {
    $options = @('build', '--locked', '-p', 'glint-app', '--bin', 'glint', '--message-format=json-render-diagnostics')
    if ($TargetDir) { $options += @('--target-dir', $TargetDir) }
    if ($Release) { $options += '--release' }
    $binary = cargo @options | ConvertFrom-Json | Where-Object {
        $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'glint' -and $_.executable
    } | Select-Object -ExpandProperty executable
    if ($LASTEXITCODE -ne 0 -or @($binary).Count -ne 1) { throw 'Could not build glint.exe for desktop E2E.' }

    # Windows PowerShell provides the desktop UI Automation and System.Drawing assemblies.
    powershell.exe -NoProfile -NonInteractive -Mta -File "$PSScriptRoot/scenarios.ps1" -Executable $binary
    if ($LASTEXITCODE) { throw 'Glint desktop E2E failed.' }
} finally {
    Pop-Location
}
