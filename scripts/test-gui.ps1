# Run CPUI offscreen tests without opening a desktop window or updating references.
[CmdletBinding(DefaultParameterSetName = 'Worktree')]
param(
    [Parameter(ParameterSetName = 'Stop')][switch]$StopHook,
    [Parameter(ParameterSetName = 'Index')][switch]$Staged
)

$ErrorActionPreference = 'Stop'
$root = (Get-Item -LiteralPath "$PSScriptRoot/..").FullName
$inputs = @('crates', 'Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', '.cargo', 'scripts/test-gui.ps1')
$previousUpdate = $env:CPUI_UPDATE_SNAPSHOTS
$env:CPUI_UPDATE_SNAPSHOTS = '0'
$export = $null
Push-Location -LiteralPath $root
try {
    if ($StopHook) {
        # Never include conversation contents or arbitrary test output in a continuation prompt.
        $eventData = [Console]::In.ReadToEnd() | ConvertFrom-Json
        if ($eventData.hook_event_name -ne 'Stop') { throw 'Expected a Codex Stop event.' }
        if ($eventData.stop_hook_active) { return '{}' }
        $changes = git status --porcelain --untracked-files=normal -- @inputs
        if ($LASTEXITCODE) { throw 'Could not check GUI inputs.' }
        if (-not $changes) { return '{}' }
    }

    $options = @('test', '--locked', '-p', 'glint-ui', '--all-targets', '--no-fail-fast')
    if ($Staged) {
        # A working-tree run can pass using a fix or reference PNG missing from the index.
        $unstaged = git ls-files --modified --others --exclude-standard -- @inputs
        if ($LASTEXITCODE) { throw 'Could not inspect the Git index.' }
        if ($unstaged) {
            $path = Join-Path $root "target/gui-index-$([guid]::NewGuid())"
            $export = New-Item -ItemType Directory -Path $path
            $prefix = $export.FullName.Replace('\', '/') + '/'
            git checkout-index --all "--prefix=$prefix"
            if ($LASTEXITCODE) { throw 'Could not export the staged files.' }
            Set-Location -LiteralPath $export.FullName
            # Cargo can reuse a newer binary from another checkout of the same package.
            $options += @('--target-dir', (Join-Path $root 'target/gui-index-build'))
        }
    }

    if ($StopHook) {
        # Windows PowerShell treats redirected native stderr as error records.
        $null = New-Item -ItemType Directory -Force -Path (Join-Path $root 'target')
        $log = Join-Path $root 'target/gui-stop.log'
        $cargo = (Get-Command cargo -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
        $ErrorActionPreference = 'Continue'
        & $cargo @options 2>&1 | ForEach-Object { $_.ToString() } | Set-Content -LiteralPath $log -Encoding utf8
        $ErrorActionPreference = 'Stop'
        if ($LASTEXITCODE -ne 0) { throw 'GUI regression check failed.' }
        return '{}'
    }

    Write-Host 'Glint: running offscreen GUI checks.'
    cargo @options
    if ($LASTEXITCODE) { throw 'Glint GUI tests failed.' }
} catch {
    if (-not $StopHook) { throw }
    @{
        decision = 'block'
        reason = 'Glint GUI checks failed. Inspect target/gui-stop.log or run ./scripts/test-gui.ps1 from the repository root. Fix regressions within the requested scope and rerun the checks. Never update snapshots to silence a failure. Report any unresolved failure.'
    } | ConvertTo-Json -Compress
} finally {
    Pop-Location
    $env:CPUI_UPDATE_SNAPSHOTS = $previousUpdate
    if ($export) {
        $actual = (Resolve-Path -LiteralPath $export.FullName).ProviderPath
        if ($actual -ne $path -or $export.Parent.FullName -ne (Join-Path $root 'target')) {
            throw 'Unexpected GUI test export path.'
        }
        Remove-Item -LiteralPath $actual -Recurse -Force
    }
}
