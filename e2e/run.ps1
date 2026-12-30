# Build the real app. Cargo reports its path even when the build directory is overridden.
[CmdletBinding()]
param([string]$TargetDir, [switch]$Release, [switch]$Sdl3, [switch]$NoDefaultFeatures)

$ErrorActionPreference = 'Stop'
if ($Sdl3 -and $NoDefaultFeatures) { throw 'Choose one feature configuration.' }
if ($env:OS -ne 'Windows_NT' -or -not [Environment]::UserInteractive -or
    [Diagnostics.Process]::GetCurrentProcess().SessionId -eq 0) {
    throw 'Glint desktop E2E requires an interactive Windows desktop.'
}

Push-Location -LiteralPath "$PSScriptRoot/.."
try {
    $options = @('build', '--locked', '-p', 'glint-app', '--bin', 'glint', '--message-format=json-render-diagnostics')
    if ($TargetDir) { $options += @('--target-dir', $TargetDir) }
    if ($Release) { $options += '--release' }
    if ($Sdl3) { $options += @('--features', 'sdl3') }
    if ($NoDefaultFeatures) { $options += '--no-default-features' }
    $binary = cargo @options | ConvertFrom-Json | Where-Object {
        $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'glint' -and $_.executable
    } | Select-Object -ExpandProperty executable
    if ($LASTEXITCODE -ne 0 -or @($binary).Count -ne 1) { throw 'Could not build glint.exe for desktop E2E.' }

    # Windows PowerShell provides the desktop UI Automation and System.Drawing assemblies.
    $scenarios = @('-Executable', $binary)
    if ($NoDefaultFeatures) { $scenarios += '-ImageOnly' }
    powershell.exe -NoProfile -NonInteractive -Mta -File "$PSScriptRoot/scenarios.ps1" @scenarios
    if ($LASTEXITCODE) { throw 'Glint desktop E2E failed.' }
} finally {
    Pop-Location
}
