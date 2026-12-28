# Windows UI Automation driver. Scope all queries to windows owned by this run.
using namespace System.Windows.Automation

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes

function Start-GlintProcess([string]$Arguments) {
    $start = [Diagnostics.ProcessStartInfo]::new($Executable, $Arguments)
    $start.WorkingDirectory = $caseFolder
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    [Diagnostics.Process]::Start($start)
}

function Stop-TestProcess($Process) {
    if (-not $Process) { return }
    try {
        if (-not $Process.HasExited) {
            $Process.Kill()
            if (-not $Process.WaitForExit(5000)) { throw 'Test process did not stop.' }
        }
    } finally {
        $Process.Dispose()
    }
}

function Send-GlintLaunch([string]$Arguments) {
    if ($app.HasExited) { throw 'Glint stopped before the second launch.' }
    $second = Start-GlintProcess $Arguments
    try {
        if (-not $second.WaitForExit(8000) -or $second.ExitCode -ne 0 -or $app.HasExited) {
            throw 'The second launch did not return to the resident instance.'
        }
    } finally {
        Stop-TestProcess $second
    }
}

function Wait-GlintState([string]$Description, [scriptblock]$Check) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        if ($app.HasExited) { throw "Glint exited while waiting for $Description." }
        try {
            $result = & $Check
            if ($result) { return $result }
        } catch [ElementNotAvailableException] {
            # A changing window can invalidate a UIA element between lookup and inspection.
        }
        Start-Sleep -Milliseconds 80
    } while ($clock.Elapsed.TotalSeconds -lt 12)
    throw "Timed out waiting for $Description."
}

function Get-GlintWindows {
    $owner = [PropertyCondition]::new([AutomationElement]::ProcessIdProperty, $app.Id)
    [AutomationElement]::RootElement.FindAll([TreeScope]::Children, $owner) |
        Where-Object { $_.Current.Name }
}

function Wait-GlintControl([string]$Role, [string]$Name, [switch]$DialogId) {
    $property = [AutomationElement]::NameProperty
    if ($DialogId) { $property = [AutomationElement]::AutomationIdProperty }
    $selector = [AndCondition]::new(
        [PropertyCondition]::new([AutomationElement]::ControlTypeProperty, [ControlType]::$Role),
        [PropertyCondition]::new($property, $Name)
    )
    Wait-GlintState "$Role '$Name'" {
        foreach ($window in (Get-GlintWindows)) {
            if ($DialogId -and $window.Current.ClassName -ne '#32770') { continue }
            $control = $window.FindFirst([TreeScope]::Descendants, $selector)
            if ($control -and $control.Current.IsEnabled) { return $control }
        }
    }
}

function Invoke-GlintButton([string]$Name) {
    $button = Wait-GlintControl Button $Name
    $button.GetCurrentPattern([InvokePattern]::Pattern).Invoke()
}

function Select-GlintOption([string]$Name) {
    $option = Wait-GlintControl RadioButton $Name
    $option.GetCurrentPattern([SelectionItemPattern]::Pattern).Select()
}

function Assert-GlintOption([string]$Name) {
    $option = Wait-GlintControl RadioButton $Name
    if (-not $option.GetCurrentPattern([SelectionItemPattern]::Pattern).Current.IsSelected) {
        throw "Glint lost the selected option '$Name'."
    }
}

function Save-GlintCopy([string]$Destination) {
    Invoke-GlintButton 'Save PNG copy'
    # Common dialog IDs identify the filename and confirmation across Windows locales.
    $edit = Wait-GlintControl Edit '1001' -DialogId
    $value = $edit.GetCurrentPattern([ValuePattern]::Pattern)
    $value.SetValue($Destination)
    if ($value.Current.Value -ne $Destination) { throw 'The save dialog did not accept the test path.' }
    $save = Wait-GlintControl Button '1' -DialogId
    $save.GetCurrentPattern([InvokePattern]::Pattern).Invoke()
    $null = Wait-GlintState 'a published PNG copy' { [IO.File]::Exists($Destination) }
}
