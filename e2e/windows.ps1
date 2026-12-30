# Windows UI Automation driver. Scope all queries to windows owned by this run.
using namespace System.Windows.Automation

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes

# UI Automation cannot press a global shortcut or draw on a custom canvas.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class GlintTestInput {
    [StructLayout(LayoutKind.Sequential)]
    private struct Point { public int X, Y; }
    [DllImport("user32.dll")] private static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] private static extern IntPtr WindowFromPhysicalPoint(Point point);
    [DllImport("user32.dll")] private static extern IntPtr GetDC(IntPtr window);
    [DllImport("user32.dll")] private static extern int ReleaseDC(IntPtr window, IntPtr dc);
    [DllImport("gdi32.dll")] private static extern uint GetPixel(IntPtr dc, int x, int y);
    [DllImport("user32.dll")] private static extern bool ScreenToClient(IntPtr window, ref Point point);
    [DllImport("user32.dll")] private static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    // A newly painted window can still be fading in on the composited desktop.
    // Wait for the same known patch the capture worker will see before sending Alt+A.
    public static bool FixturePresented(int window, int x, int y) {
        if (!ShowsFixture(window, x, y)) return false;
        var previous = SetThreadDpiAwarenessContext(new IntPtr(-4));
        try {
            if (WindowFromPhysicalPoint(new Point { X = x, Y = y }) != new IntPtr(window)) return false;
            var dc = GetDC(IntPtr.Zero);
            if (dc == IntPtr.Zero) return false;
            try {
                return GetPixel(dc, x, y) == 0x004060E0;
            } finally {
                ReleaseDC(IntPtr.Zero, dc);
            }
        } finally {
            if (previous != IntPtr.Zero) SetThreadDpiAwarenessContext(previous);
        }
    }
    // Read one point inside the test window. Never return desktop colors to the driver.
    public static bool ShowsFixture(int window, int x, int y) {
        return ShowsColor(window, x, y, 0x004060E0);
    }
    public static bool ShowsMosaic(int window, int x, int y) {
        return ShowsColor(window, x, y, 0x005A4A40);
    }
    private static bool ShowsColor(int window, int x, int y, uint expected) {
        var handle = new IntPtr(window);
        var point = new Point { X = x, Y = y };
        if (window == 0 || WindowFromPhysicalPoint(point) != handle) return false;
        // UI Automation gives physical pixels. Use per-monitor V2 coordinates only for this read.
        var previous = SetThreadDpiAwarenessContext(new IntPtr(-4));
        try {
            if (!ScreenToClient(handle, ref point)) return false;
            var dc = GetDC(handle);
            if (dc == IntPtr.Zero) return false;
            try {
                // COLORREF stores red in the least significant byte.
                return GetPixel(dc, point.X, point.Y) == expected;
            } finally {
                ReleaseDC(handle, dc);
            }
        } finally {
            if (previous != IntPtr.Zero) SetThreadDpiAwarenessContext(previous);
        }
    }
    [DllImport("user32.dll")] private static extern bool GetPhysicalCursorPos(out Point point);
    [DllImport("user32.dll")] private static extern bool SetPhysicalCursorPos(int x, int y);
    [DllImport("user32.dll")] private static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] private static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] private static extern bool RegisterHotKey(IntPtr window, int id, uint mods, uint key);
    [DllImport("user32.dll")] private static extern bool UnregisterHotKey(IntPtr window, int id);
    public static bool ReserveAltA() { return RegisterHotKey(IntPtr.Zero, 1, 1, 0x41); }
    public static bool ReleaseAltA() { return UnregisterHotKey(IntPtr.Zero, 1); }
    public static bool Focused(int window) {
        return window != 0 && GetForegroundWindow() == new IntPtr(window);
    }
    public static void Key(int window, byte key, bool alt) {
        if (!Focused(window)) throw new InvalidOperationException("Glint lost focus before key press.");
        if (alt) keybd_event(0x12, 0, 0, UIntPtr.Zero);
        keybd_event(key, 0, 0, UIntPtr.Zero);
        keybd_event(key, 0, 2, UIntPtr.Zero);
        if (alt) keybd_event(0x12, 0, 2, UIntPtr.Zero);
    }
    public static void Pointer(int window, int x, int y, int side, bool secondary, Action held, Action settled) {
        Pointer(window, x, y, side, secondary, null, held, null, settled);
    }
    public static void Pointer(int window, int x, int y, int side, bool secondary, Action hover, Action held, Action moved, Action settled) {
        Point saved;
        if (!GetPhysicalCursorPos(out saved)) throw new InvalidOperationException("Cursor unavailable.");
        try {
            if (!SetPhysicalCursorPos(x, y)) throw new InvalidOperationException("Cursor move failed.");
            System.Threading.Thread.Sleep(100);
            Point current;
            var end = new Point { X = x + side, Y = y + side };
            // Foreground activation can precede hit testing during a native
            // window transition. Never click through or reclaim a moved pointer.
            var timeout = System.Diagnostics.Stopwatch.StartNew();
            for (;;) {
                if (!GetPhysicalCursorPos(out current)) throw new InvalidOperationException("Cursor unavailable before press.");
                if (current.X != x || current.Y != y)
                    throw new InvalidOperationException(String.Format("Pointer moved before press (delta {0}, {1}).", current.X - x, current.Y - y));
                if (window != 0 && WindowFromPhysicalPoint(current) == new IntPtr(window) &&
                    WindowFromPhysicalPoint(end) == new IntPtr(window)) break;
                if (timeout.ElapsedMilliseconds > 1500)
                    throw new InvalidOperationException("Test overlay does not own the pointer target.");
                System.Threading.Thread.Sleep(40);
            }
            if (hover != null) hover();
            if (!GetPhysicalCursorPos(out current) || current.X != x || current.Y != y ||
                WindowFromPhysicalPoint(current) != new IntPtr(window))
                throw new InvalidOperationException("Pointer target changed before press.");
            mouse_event(secondary ? 0x0008u : 0x0002u, 0, 0, 0, UIntPtr.Zero);
            try {
                // Wait for the press to reach the overlay before moving the pointer.
                if (held != null) held();
                if (side != 0) {
                    if (WindowFromPhysicalPoint(end) != new IntPtr(window) || !SetPhysicalCursorPos(end.X, end.Y))
                        throw new InvalidOperationException("Drag failed.");
                    if (moved != null) moved();
                    else System.Threading.Thread.Sleep(100);
                    if (!GetPhysicalCursorPos(out current) || current.X != end.X || current.Y != end.Y)
                        throw new InvalidOperationException("Pointer moved before release.");
                }
            } finally {
                mouse_event(secondary ? 0x0010u : 0x0004u, 0, 0, 0, UIntPtr.Zero);
            }
            // CPUI samples the latest coordinates in a frame. Restoring the cursor before
            // the release reaches the overlay could turn it into another drag position.
            settled();
        } finally {
            SetPhysicalCursorPos(saved.X, saved.Y);
        }
    }
}
'@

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

function Find-GlintControl([string]$Role, [string]$Name, [switch]$DialogId) {
    $property = [AutomationElement]::NameProperty
    if ($DialogId) { $property = [AutomationElement]::AutomationIdProperty }
    $selector = [AndCondition]::new(
        [PropertyCondition]::new([AutomationElement]::ControlTypeProperty, [ControlType]::$Role),
        [PropertyCondition]::new($property, $Name)
    )
    foreach ($window in (Get-GlintWindows)) {
        if ($DialogId -and $window.Current.ClassName -ne '#32770') { continue }
        $control = $window.FindFirst([TreeScope]::Descendants, $selector)
        if ($control -and $control.Current.IsEnabled) { return $control }
    }
}

function Wait-GlintControl([string]$Role, [string]$Name, [switch]$DialogId) {
    Wait-GlintState "$Role '$Name'" { Find-GlintControl $Role $Name -DialogId:$DialogId }
}

function Wait-GlintFocus([string]$Title) {
    Wait-GlintState "focus on '$Title'" {
        Get-GlintWindows | Where-Object {
            $_.Current.Name -eq $Title -and [GlintTestInput]::Focused($_.Current.NativeWindowHandle)
        }
    }
}

function Close-GlintWindow($Window) {
    $Window.GetCurrentPattern([WindowPattern]::Pattern).Close()
}

function Invoke-GlintButton([string]$Name) {
    $button = Wait-GlintControl Button $Name
    $button.GetCurrentPattern([InvokePattern]::Pattern).Invoke()
}

function Click-SelectionButton([int]$Handle, [string]$Name, [scriptblock]$Settled) {
    $button = Wait-GlintControl Button $Name
    $rect = $button.Current.BoundingRectangle
    [GlintTestInput]::Pointer($Handle, [int]($rect.Left + $rect.Width / 2), [int]($rect.Top + $rect.Height / 2), 0, $false, $null, $Settled)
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
