# Local verification entry point for developers, Codex Stop and Git pre-commit.
[CmdletBinding(DefaultParameterSetName = 'Worktree')]
param(
    [Parameter(ParameterSetName = 'Stop')][switch]$StopHook,
    [Parameter(ParameterSetName = 'Index')][switch]$Staged
)

$ErrorActionPreference = 'Stop'
$root = (Get-Item -LiteralPath "$PSScriptRoot/..").FullName
$inputs = @(
    'crates', 'Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', '.cargo',
    'e2e', 'scripts/test-gui.ps1', 'scripts/test-local.ps1', '.githooks/pre-commit', '.codex/hooks.json'
)

function Invoke-StopChecks {
    # Keep the Stop protocol separate from native diagnostics and test output.
    $eventData = [Console]::In.ReadToEnd() | ConvertFrom-Json
    if ($eventData.hook_event_name -ne 'Stop') { throw 'Expected a Codex Stop event.' }
    if ($eventData.stop_hook_active) { return '{}' }
    $changes = git status --porcelain --untracked-files=normal -- @inputs
    if ($LASTEXITCODE) { throw 'Could not check test inputs.' }
    if (-not $changes) { return '{}' }

    $null = New-Item -ItemType Directory -Force -Path (Join-Path $root 'target')
    $log = Join-Path $root 'target/local-stop.log'
    $shell = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
    # Windows PowerShell treats redirected native stderr as error records.
    $ErrorActionPreference = 'Continue'
    & $shell -NoProfile -NonInteractive -File $PSCommandPath 2>&1 |
        ForEach-Object { $_.ToString() } | Set-Content -LiteralPath $log -Encoding utf8 -ErrorAction Stop
    if ($LASTEXITCODE -ne 0) { throw 'Local verification failed.' }
    return '{}'
}

$previousUpdate = $env:CPUI_UPDATE_SNAPSHOTS
$env:CPUI_UPDATE_SNAPSHOTS = '0'
$export = $null
Push-Location -LiteralPath $root
try {
    if ($StopHook) {
        Invoke-StopChecks
        return
    }

    $cargoOptions = @()
    $desktopOptions = @{}
    if ($Staged) {
        # Both layers must use the same proposed sources, tests, fixtures and executable.
        $unstaged = git ls-files --modified --others --exclude-standard -- @inputs
        if ($LASTEXITCODE) { throw 'Could not inspect the Git index.' }
        if ($unstaged) {
            $path = Join-Path $root "target/local-index-$([guid]::NewGuid())"
            $export = New-Item -ItemType Directory -Path $path
            $prefix = $export.FullName.Replace('\', '/') + '/'
            git checkout-index --all "--prefix=$prefix"
            if ($LASTEXITCODE) { throw 'Could not export the staged files.' }
            Set-Location -LiteralPath $export.FullName
            $desktopOptions.TargetDir = Join-Path $root 'target/local-index-build'
            $cargoOptions = @('--target-dir', $desktopOptions.TargetDir)
        }
    }

    Write-Output 'Glint: running workspace tests including offscreen GUI checks.'
    cargo test --workspace --all-targets --locked --no-fail-fast @cargoOptions
    if ($LASTEXITCODE) { throw 'Glint workspace tests failed.' }
    if ($env:OS -eq 'Windows_NT') {
        Write-Output 'Glint: running Windows desktop E2E.'
        & ./e2e/run.ps1 @desktopOptions
    } else {
        Write-Output 'Glint: Windows desktop E2E is unavailable on this platform.'
    }
} catch {
    if (-not $StopHook) { throw }
    @{
        decision = 'block'
        reason = 'Glint checks failed. Inspect target/local-stop.log or run ./scripts/test-local.ps1. Fix regressions in scope and rerun. Never update snapshots to silence failures or close a user process. Report unresolved failures.'
    } | ConvertTo-Json -Compress
} finally {
    Pop-Location
    $env:CPUI_UPDATE_SNAPSHOTS = $previousUpdate
    if ($export) {
        $actual = (Resolve-Path -LiteralPath $export.FullName).ProviderPath
        if ($actual -ne $path -or $export.Parent.FullName -ne (Join-Path $root 'target')) {
            throw 'Unexpected test export path.'
        }
        Remove-Item -LiteralPath $actual -Recurse -Force
    }
}
