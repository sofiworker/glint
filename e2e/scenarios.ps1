# Run through run.ps1 so that the executable comes from the checkout under test.
param([Parameter(Mandatory)][string]$Executable, [switch]$ImageOnly)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
. "$PSScriptRoot/windows.ps1"

function New-TestPhoto([string]$Path, [int]$Width) {
    $photo = [System.Drawing.Bitmap]::new($Width, 32)
    try {
        $photo.SetPixel(0, 0, [System.Drawing.Color]::Red)
        $photo.SetPixel($Width - 1, 0, [System.Drawing.Color]::Lime)
        $photo.SetPixel(0, 31, [System.Drawing.Color]::Blue)
        $photo.SetPixel($Width - 1, 31, [System.Drawing.Color]::Yellow)
        # These become opposite corners of the centered square after rotation.
        $photo.SetPixel($Width - 9, 0, [System.Drawing.Color]::Magenta)
        $photo.SetPixel(8, 31, [System.Drawing.Color]::Cyan)
        $photo.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $photo.Dispose()
    }
}

function Assert-RotatedCopy([string]$Path) {
    $photo = [System.Drawing.Bitmap]::new($Path)
    try {
        if ($photo.RawFormat.Guid -ne [System.Drawing.Imaging.ImageFormat]::Png.Guid -or
            $photo.Width -ne 32 -or $photo.Height -ne 48) { throw 'Incorrect PNG type or dimensions.' }
        if ($photo.GetPixel(0, 0).ToArgb() -ne [System.Drawing.Color]::Lime.ToArgb() -or
            $photo.GetPixel(31, 0).ToArgb() -ne [System.Drawing.Color]::Yellow.ToArgb() -or
            $photo.GetPixel(0, 47).ToArgb() -ne [System.Drawing.Color]::Red.ToArgb() -or
            $photo.GetPixel(31, 47).ToArgb() -ne [System.Drawing.Color]::Blue.ToArgb() -or
            $photo.GetPixel(1, 1).A -ne 0) { throw 'Incorrect rotation or transparency in PNG copy.' }
    } finally {
        $photo.Dispose()
    }
}

function Test-SquareCrop {
    Write-Output '[E2E 5/8] Crop the reopened copy, save it and verify the selected pixels'
    $path = Join-Path $caseFolder 'square.png'
    Invoke-GlintButton 'Crop'
    Invoke-GlintButton 'Square crop'
    $null = Wait-GlintControl Text ("32 " + [char]0x00d7 + " 32 px")
    Invoke-GlintButton 'Apply'
    Save-GlintCopy $path
    $photo = [System.Drawing.Bitmap]::new($path)
    try {
        if ($photo.Width -ne 32 -or $photo.Height -ne 32 -or
            $photo.GetPixel(0, 0).ToArgb() -ne [System.Drawing.Color]::Magenta.ToArgb() -or
            $photo.GetPixel(31, 31).ToArgb() -ne [System.Drawing.Color]::Cyan.ToArgb() -or
            $photo.GetPixel(16, 16).A -ne 0) { throw 'Incorrect square crop or transparency.' }
    } finally {
        $photo.Dispose()
    }
}

function Test-Gray16Export {
    Write-Output '[E2E 6/8] Open a 16-bit grayscale PNG and preserve its sample layout on save'
    # Two rows of three big-endian samples, including values between 8-bit steps.
    $png = [Convert]::FromBase64String('iVBORw0KGgoAAAANSUhEUgAAAAMAAAACEAAAAADoj+WFAAAAFklEQVR4nGMQMgmrmLWH4d4HRqb//wEj/wY6fQCJmgAAAABJRU5ErkJggg==')
    [IO.File]::WriteAllBytes((Join-Path $caseFolder 'gray.png'), $png)
    Send-GlintLaunch 'gray.png'
    $null = Wait-GlintControl Image 'gray.png'
    Invoke-GlintButton 'Image information'
    $null = Wait-GlintControl Text 'Gray16'
    Invoke-GlintButton 'Done'
    $copy = Join-Path $caseFolder 'gray-copy.png'
    Save-GlintCopy $copy
    $bytes = [IO.File]::ReadAllBytes($copy)
    if ($bytes.Length -lt 33 -or $bytes[24] -ne 16 -or $bytes[25] -ne 0) {
        throw 'The PNG header did not preserve 16-bit grayscale.'
    }
    Invoke-GlintButton 'Close viewer'
    $null = Wait-GlintState 'the grayscale viewer to close' { -not (Get-GlintWindows) }
}

function Test-PackedImages {
    Write-Output '[E2E 7/8] Reopen Gray8 and RGB8 images and preserve the source layouts'
    # Odd-width 7 x 4 PNGs with distinct grayscale and red, green and blue samples.
    $samples = @(
        @('Gray8', 0, 'iVBORw0KGgoAAAANSUhEUgAAAAcAAAAECAAAAABnrXqhAAAAG0lEQVR4nGPg4OTi5uHlY4BQ/AwQSoABQgkCABR4AV+o/YpNAAAAAElFTkSuQmCC'),
        @('RGB8', 2, 'iVBORw0KGgoAAAANSUhEUgAAAAcAAAAECAIAAADNpLIqAAAAH0lEQVR4nGP4wu2JiRi+8nhhIoZvvN6YiOE7nw8mAgBKiCRfT3XTzQAAAABJRU5ErkJggg==')
    )
    foreach ($sample in $samples) {
        $layout, $colorType, $png = $sample
        $name = "$layout.png"
        $source = Join-Path $caseFolder $name
        $original = [Convert]::FromBase64String($png)
        [IO.File]::WriteAllBytes($source, $original)
        Send-GlintLaunch $name
        $null = Wait-GlintControl Image $name
        Invoke-GlintButton 'Image information'
        $null = Wait-GlintControl Text $layout
        Invoke-GlintButton 'Done'
        $copy = Join-Path $caseFolder "$layout-copy.png"
        Save-GlintCopy $copy
        $bytes = [IO.File]::ReadAllBytes($copy)
        if ($bytes.Length -lt 33 -or $bytes[24] -ne 8 -or $bytes[25] -ne $colorType) {
            throw "The PNG copy did not preserve $layout."
        }
        if (-not [System.Linq.Enumerable]::SequenceEqual($original, [IO.File]::ReadAllBytes($source))) {
            throw "Saving the $layout copy changed the original."
        }
        $expected = [System.Drawing.Bitmap]::new($source)
        try {
            $saved = [System.Drawing.Bitmap]::new($copy)
            try {
                if ($saved.Size -ne $expected.Size) { throw "Incorrect $layout export dimensions." }
                for ($y = 0; $y -lt $expected.Height; $y++) {
                    for ($x = 0; $x -lt $expected.Width; $x++) {
                        if ($saved.GetPixel($x, $y).ToArgb() -ne $expected.GetPixel($x, $y).ToArgb()) {
                            throw "The $layout copy changed pixel ($x, $y)."
                        }
                    }
                }
            } finally {
                $saved.Dispose()
            }
        } finally {
            $expected.Dispose()
        }
        Invoke-GlintButton 'Close viewer'
        $null = Wait-GlintState 'the viewer to close' { -not (Get-GlintWindows) }
    }
}

function Test-ViewerPresentation {
    Write-Output '[E2E 8/8] Zoom a translucent image in full screen and verify its exported alpha'
    $name = 'translucent.png'
    $source = Join-Path $caseFolder $name
    $photo = [System.Drawing.Bitmap]::new(1920, 1080)
    try {
        $graphics = [System.Drawing.Graphics]::FromImage($photo)
        try {
            $graphics.Clear([System.Drawing.Color]::FromArgb(128, 200, 55, 37))
        } finally {
            $graphics.Dispose()
        }
        $photo.Save($source, [System.Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $photo.Dispose()
    }
    $original = [IO.File]::ReadAllBytes($source)
    Send-GlintLaunch $name
    $null = Wait-GlintControl Image $name
    Invoke-GlintButton 'Full screen'
    $null = Wait-GlintControl Button 'Exit full screen'
    Invoke-GlintButton 'Zoom in'
    Invoke-GlintButton 'Fit'
    Invoke-GlintButton 'Exit full screen'
    $null = Wait-GlintControl Button 'Close viewer'
    $null = Wait-GlintControl Image $name
    $copy = Join-Path $caseFolder 'translucent-copy.png'
    Save-GlintCopy $copy
    $saved = [System.Drawing.Bitmap]::new($copy)
    try {
        if ($saved.Width -ne 1920 -or $saved.Height -ne 1080 -or $saved.GetPixel(960, 540).A -ne 128) {
            throw 'Full-screen interaction changed the saved dimensions or transparency.'
        }
    } finally {
        $saved.Dispose()
    }
    if (-not [System.Linq.Enumerable]::SequenceEqual($original, [IO.File]::ReadAllBytes($source))) {
        throw 'Full-screen interaction changed the source image.'
    }
    Invoke-GlintButton 'Close viewer'
    $null = Wait-GlintState 'the full-screen test viewer to close' { -not (Get-GlintWindows) }
}

function Test-ScreenshotSelection {
    Write-Output '[E2E screenshot] Cancel selection, then open a 48 x 48 region in the viewer'
    Send-GlintLaunch '--show'
    $null = Wait-GlintFocus 'Glint'
    $button = Wait-GlintState 'the screenshot action' {
        $registered = Find-GlintControl Button 'Screenshot (Alt+A)'
        if ($registered) { return $registered }
        Find-GlintControl Button 'Screenshot'
    }
    $title = 'Select screenshot area'
    $registered = $button.Current.Name -eq 'Screenshot (Alt+A)'
    Send-GlintLaunch '--screenshot'
    $null = Wait-GlintControl Image $title
    $overlay = Wait-GlintFocus $title
    [GlintTestInput]::Key($overlay.Current.NativeWindowHandle, 0x1B, $false)
    $null = Wait-GlintState 'Escape to close all selection windows' {
        $windows = @(Get-GlintWindows)
        $windows.Count -eq 1 -and $windows[0].Current.Name -eq 'Glint'
    }
    Invoke-GlintButton 'Back to tray'
    $null = Wait-GlintState 'the panel to close' { -not (Get-GlintWindows) }

    Send-GlintLaunch '--screenshot'
    $null = Wait-GlintControl Image $title
    $overlay = Wait-GlintFocus $title
    $rect = $overlay.Current.BoundingRectangle
    [GlintTestInput]::Pointer($overlay.Current.NativeWindowHandle, [int]($rect.Left + 80), [int]($rect.Top + 80), 0, $true, $null, {
        $null = Wait-GlintState 'right-click to close all selection windows' { -not (Get-GlintWindows) }
    })

    Test-RecordingSetup
    Test-FrozenSelection -Registered:$registered -Action Adjust
    Test-FrozenSelection -Action Keep
    Test-FrozenSelection -Action Replace
}

function Test-RecordingSetup {
    Write-Output '[E2E recording] Select a region and a new MP4, then cancel before live recording'
    $destination = Join-Path $caseFolder 'silent recording.mp4'
    Send-GlintLaunch '--screenshot'
    $null = Wait-GlintControl Image 'Select screenshot area'
    $overlay = Wait-GlintFocus 'Select screenshot area'
    $handle = $overlay.Current.NativeWindowHandle
    $rect = $overlay.Current.BoundingRectangle
    [GlintTestInput]::Pointer($handle, [int]($rect.Left + 80), [int]($rect.Top + 80), 160, $false, $null, {
        $null = Wait-GlintControl Text ('Drag to select ' + [char]0x00b7 + ' Right-click or Esc to cancel')
    }, {
        $null = Wait-GlintControl Text ("160 " + [char]0x00d7 + ' 160 px')
    }, {
        $null = Wait-GlintControl Button 'Record region'
        $null = Wait-GlintControl Text ("160 " + [char]0x00d7 + ' 160 px')
    })
    Click-SelectionButton $handle 'Record region' {
        $null = Wait-GlintControl Edit '1001' -DialogId
    }
    $edit = Wait-GlintControl Edit '1001' -DialogId
    $value = $edit.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
    $value.SetValue($destination)
    if ($value.Current.Value -ne $destination) { throw 'The MP4 path was not accepted.' }
    $save = Wait-GlintControl Button '1' -DialogId
    $save.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $null = Wait-GlintControl Text 'Silent MP4'
    $null = Wait-GlintControl Button 'Start'
    $null = Wait-GlintState 'the recording bar without frozen screens' {
        $windows = @(Get-GlintWindows)
        $windows.Count -eq 1 -and $windows[0].Current.Name -eq 'Screen recording'
    }
    Invoke-GlintButton 'Cancel'
    $null = Wait-GlintState 'recording setup to close' { -not (Get-GlintWindows) }
    if ([IO.File]::Exists($destination) -or (Get-ChildItem -LiteralPath $caseFolder -Filter 'Glint-part-*.mp4')) {
        throw 'Recording setup must not create a file.'
    }
}

function Test-FrozenSelection([switch]$Registered, [ValidateSet('Adjust', 'Keep', 'Replace')][string]$Action) {
    $title = 'Select screenshot area'
    # Freeze a known color, then dispose the fixture before selecting its former position.
    Add-Type -AssemblyName System.Windows.Forms
    $fixture = [System.Windows.Forms.Form]::new()
    $left = 80
    $top = 80
    try {
        $fixture.StartPosition = 'Manual'
        $fixture.FormBorderStyle = 'None'
        $fixture.Location = [System.Drawing.Point]::new(0, 0)
        $fixture.ClientSize = [System.Drawing.Size]::new(320, 240)
        $fixture.BackColor = [System.Drawing.Color]::FromArgb(224, 96, 64)
        $fixture.Show()
        $fixture.Activate()
        $handle = $fixture.Handle.ToInt32()
        $null = Wait-GlintState 'the synthetic color patch in the foreground' {
            [System.Windows.Forms.Application]::DoEvents()
            [GlintTestInput]::Focused($handle) -and [GlintTestInput]::FixturePresented($handle, $left, $top) -and
                [GlintTestInput]::FixturePresented($handle, $left + 48, $top + 48)
        }
        $frame = [System.Windows.Automation.AutomationElement]::FromHandle($fixture.Handle).Current.BoundingRectangle
        $fixtureSize = [string][int]$frame.Width + ' ' + [char]0x00d7 + ' ' + [int]$frame.Height + ' px'
        if ($Registered) {
            Write-Output '[E2E screenshot] Sending registered Alt+A with Glint in the tray'
            [GlintTestInput]::Key($handle, 0x41, $true)
        } else {
            Write-Output '[E2E screenshot] Using the launch command'
            Send-GlintLaunch '--screenshot'
        }
        $null = Wait-GlintControl Image $title
    } finally {
        $fixture.Dispose()
    }
    $overlay = Wait-GlintState 'the overlay covering the test patch' {
        Get-GlintWindows | Where-Object {
            $_.Current.Name -eq $title -and $_.Current.BoundingRectangle.Contains($left, $top)
        } | Select-Object -First 1
    }
    $handle = $overlay.Current.NativeWindowHandle
    $firstSize = "48 " + [char]0x00d7 + ' 48 px'
    $dimensions = if ($Action -eq 'Adjust') { $firstSize } else { "56 " + [char]0x00d7 + ' 56 px' }
    # Wait for CPUI to acknowledge both endpoints. A newly shown overlay can
    # still show the initial empty hint before it has seen the hover or press.
    $hover = {
        $null = Wait-GlintControl Text ('Click to select window ' + [char]0x00b7 + ' Drag for a region')
        $null = Wait-GlintControl Text $fixtureSize
    }
    $drawing = {
        $null = Wait-GlintControl Text ('Drag to select ' + [char]0x00b7 + ' Right-click or Esc to cancel')
    }
    $adjusting = {
        $null = Wait-GlintState 'drag to hide the toolbar' { -not (Find-GlintControl Button 'Reselect') }
    }
    $selected = {
        $null = Wait-GlintControl Button 'Reselect'
        $null = Wait-GlintControl Text $dimensions
    }
    if ($Action -eq 'Adjust') {
        Write-Output '[E2E screenshot] Click frozen window, reselect, move and resize'
        [GlintTestInput]::Pointer($handle, $left, $top, 0, $false, $hover, $drawing, $null, {
            $null = Wait-GlintControl Button 'Reselect'
            $null = Wait-GlintControl Text $fixtureSize
        })
        Click-SelectionButton $handle 'Reselect' {
            $null = Wait-GlintState 'reselection to hide the toolbar' { -not (Find-GlintControl Button 'Reselect') }
        }
        [GlintTestInput]::Pointer($handle, $left, $top, 40, $false, $hover, $drawing, {
            $null = Wait-GlintControl Text ("40 " + [char]0x00d7 + ' 40 px')
        }, {
            $null = Wait-GlintControl Button 'Reselect'
            $null = Wait-GlintControl Text ("40 " + [char]0x00d7 + ' 40 px')
        })
        # Moving the center by 24 puts the bottom-right handle at offset 64.
        [GlintTestInput]::Pointer($handle, ($left + 20), ($top + 20), 24, $false, $adjusting, {
            $null = Wait-GlintControl Button 'Reselect'
        })
        [GlintTestInput]::Pointer($handle, ($left + 64), ($top + 64), 8, $false, $adjusting, $selected)
        Test-SelectionMarkup $handle ($left + 24) ($top + 24)
        Click-SelectionButton $handle 'Edit' { $null = Wait-GlintControl Image 'Screenshot' }
    } else {
        [GlintTestInput]::Pointer($handle, $left, $top, 56, $false, $hover, $drawing, {
            $null = Wait-GlintControl Text $dimensions
        }, $selected)
        $overlay = Wait-GlintFocus $title
        [GlintTestInput]::Key($overlay.Current.NativeWindowHandle, 0x0D, $false)
        Write-Output "[E2E screenshot] $Action the unsaved screenshot after Enter"
        $null = Wait-GlintControl Button 'Keep current'
        if ($Action -eq 'Keep') {
            Invoke-GlintButton 'Keep current'
            $dimensions = $firstSize
        } else {
            Invoke-GlintButton 'Replace'
        }
        $null = Wait-GlintState 'the replacement prompt to close' { -not (Find-GlintControl Button 'Keep current') }
    }
    $canvas = Wait-GlintControl Image 'Screenshot'
    $null = Wait-GlintState 'the original test color in the editor' {
        $viewer = Get-GlintWindows | Where-Object { $_.Current.Name -like 'Screenshot*' } | Select-Object -First 1
        $bounds = $canvas.Current.BoundingRectangle
        $x = [int]($bounds.Left + $bounds.Width / 2)
        $y = [int]($bounds.Top + $bounds.Height / 2)
        if (-not $viewer) { return $false }
        $window = $viewer.Current.NativeWindowHandle
        # The 48 px image fits at 1:1. Keeping it also keeps its flattened mask.
        [GlintTestInput]::ShowsFixture($window, $x, $y) -and $(
            if ($Action -eq 'Replace') { [GlintTestInput]::ShowsFixture($window, $x - 12, $y - 12) }
            else { [GlintTestInput]::ShowsMosaic($window, $x - 12, $y - 12) }
        )
    }
    Invoke-GlintButton 'Image information'
    $null = Wait-GlintControl Text $dimensions
    $null = Wait-GlintControl Text 'RGBA8'
    $null = Wait-GlintControl Text 'No'
    Invoke-GlintButton 'Done'
    if ($Action -ne 'Replace') { return }
    Invoke-GlintButton 'Close viewer'
    $null = Wait-GlintState 'the screenshot viewer to close' { -not (Get-GlintWindows) }
}

function Test-SelectionMarkup([int]$Handle, [int]$Left, [int]$Top) {
    Write-Output '[E2E screenshot] Mask a corner, undo, redo, cancel Save and keep the mask in Edit'
    Click-SelectionButton $Handle 'Mosaic' {
        # Entering a tool hides the white resize handles.
        $null = Wait-GlintState 'the top center handle to disappear' {
            [GlintTestInput]::ShowsFixture($Handle, $Left + 24, $Top + 3)
        }
    }
    $masked = {
        $null = Wait-GlintControl Button 'Undo (Ctrl+Z)'
        $null = Wait-GlintState 'the first opaque mosaic block' {
            [GlintTestInput]::ShowsMosaic($Handle, $Left + 12, $Top + 12)
        }
    }
    [GlintTestInput]::Pointer($Handle, ($Left + 6), ($Top + 6), 12, $false, {
        $null = Wait-GlintState 'the markup drag to hide the toolbar' { -not (Find-GlintControl Button 'Edit') }
    }, $masked)
    Click-SelectionButton $Handle 'Undo (Ctrl+Z)' {
        $null = Wait-GlintControl Button 'Redo (Ctrl+Y)'
        $null = Wait-GlintState 'the redacted patch to revert' {
            [GlintTestInput]::ShowsFixture($Handle, $Left + 12, $Top + 12)
        }
    }
    Click-SelectionButton $Handle 'Redo (Ctrl+Y)' $masked
    Click-SelectionButton $Handle 'Save screenshot as PNG' {
        $null = Wait-GlintControl Edit '1001' -DialogId
    }
    $cancel = Wait-GlintControl Button '2' -DialogId
    $cancel.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    & $masked
}

function Test-ScreenshotConflict {
    Write-Output '[E2E screenshot] Hold Alt+A and verify button fallback and window cancellation'
    if (Get-Process -Name glint -ErrorAction SilentlyContinue) {
        throw 'Glint is already running before the shortcut conflict test.'
    }
    $reserved = [GlintTestInput]::ReserveAltA()
    $app = $null
    try {
        $app = Start-GlintProcess '--show'
        Select-GlintOption 'English'
        $null = Wait-GlintControl Text 'Alt+A is unavailable. Use the screenshot button or tray menu.'
        Invoke-GlintButton 'Screenshot'
        $title = 'Select screenshot area'
        $null = Wait-GlintControl Image $title
        $overlay = Wait-GlintFocus $title
        Close-GlintWindow $overlay
        $null = Wait-GlintState 'window close to cancel the selection' {
            $windows = @(Get-GlintWindows)
            $windows.Count -eq 1 -and $windows[0].Current.Name -eq 'Glint'
        }
        Invoke-GlintButton 'Quit'
        if (-not $app.WaitForExit(8000) -or $app.ExitCode -ne 0) { throw 'Glint did not quit after conflict.' }
    } finally {
        try {
            Stop-TestProcess $app
        } finally {
            if ($reserved -and -not [GlintTestInput]::ReleaseAltA()) { throw 'Could not release test Alt+A.' }
        }
    }
}

function Test-ResidentSession {
    Write-Output '[E2E 1/8] Select preferences, return to tray and reactivate the same instance'
    Select-GlintOption 'English'
    Select-GlintOption 'Dark'
    Invoke-GlintButton 'Back to tray'
    $null = Wait-GlintState 'preferences to close' { -not (Get-GlintWindows) }
    Send-GlintLaunch
    Assert-GlintOption 'English'
    Assert-GlintOption 'Dark'
    Invoke-GlintButton 'Back to tray'
    $null = Wait-GlintState 'the resident tray session' { -not (Get-GlintWindows) }
}

function Test-VideoPlayback {
    Write-Output '[E2E video] Pause, enter full screen, resume, replay, switch to an image and close during playback'
    Copy-Item -LiteralPath "$PSScriptRoot/fixtures/colors.webm" -Destination (Join-Path $caseFolder 'clip.WEBM')
    Send-GlintLaunch 'clip.WEBM'
    Invoke-GlintButton 'Pause video'
    $null = Wait-GlintControl Button 'Resume video'
    Invoke-GlintButton 'Seek forward one second'
    Invoke-GlintButton 'Seek back one second'
    Invoke-GlintButton 'Full screen'
    Invoke-GlintButton 'Exit full screen'
    Invoke-GlintButton 'Resume video'
    $null = Wait-GlintControl Button 'Pause video'
    Invoke-GlintButton 'Replay video'
    $null = Wait-GlintControl Button 'Pause video'
    Send-GlintLaunch 'export.png'
    $null = Wait-GlintControl Image 'export.png'
    $null = Wait-GlintControl Button 'Save PNG copy'
    Send-GlintLaunch 'clip.WEBM'
    $null = Wait-GlintControl Button 'Pause video'
    Invoke-GlintButton 'Close viewer'
    $null = Wait-GlintState 'the playing viewer to close' { -not (Get-GlintWindows) }
}

function Test-ViewerExport {
    Write-Output '[E2E 2/8] Open a relative path and navigate past an unreadable file'
    $source = Join-Path $caseFolder 'Frame 10.png'
    $copy = Join-Path $caseFolder 'export.png'
    # Different dimensions catch a navigation that changes only the file label.
    New-TestPhoto (Join-Path $caseFolder 'Frame 1.png') -Width 64
    [IO.File]::WriteAllText((Join-Path $caseFolder 'Frame 2.jpg'), 'invalid JPEG')
    New-TestPhoto $source -Width 48
    $original = [IO.File]::ReadAllBytes($source)
    Send-GlintLaunch '"Frame 1.png"'
    $null = Wait-GlintControl Image 'Frame 1.png'
    Invoke-GlintButton 'Next image'
    $null = Wait-GlintControl Image 'Frame 10.png'

    Write-Output '[E2E 3/8] Rotate left, check dimensions and save through the Windows dialog'
    Invoke-GlintButton 'Rotate left'
    Invoke-GlintButton 'Image information'
    $null = Wait-GlintControl Text ("32 " + [char]0x00d7 + " 48 px")
    Invoke-GlintButton 'Done'
    Save-GlintCopy $copy
    Assert-RotatedCopy $copy
    if (-not [System.Linq.Enumerable]::SequenceEqual($original, [IO.File]::ReadAllBytes($source))) {
        throw 'The source image changed.'
    }

    Write-Output '[E2E 4/8] Close the viewer and reopen the exported copy'
    Invoke-GlintButton 'Close viewer'
    $null = Wait-GlintState 'the viewer to close' { -not (Get-GlintWindows) }
    Send-GlintLaunch 'export.png'
    $null = Wait-GlintControl Image 'export.png'
    $beforeCrop = [IO.File]::ReadAllBytes($copy)
    Test-SquareCrop
    if (-not [System.Linq.Enumerable]::SequenceEqual($beforeCrop, [IO.File]::ReadAllBytes($copy))) {
        throw 'Cropping changed the reopened file.'
    }
    Invoke-GlintButton 'Close viewer'
    $null = Wait-GlintState 'the reopened viewer to close' { -not (Get-GlintWindows) }
    Test-Gray16Export
    Test-PackedImages
    Test-ViewerPresentation
    Test-ScreenshotSelection
    if (-not $ImageOnly) { Test-VideoPlayback }
    Send-GlintLaunch '--show'
    Invoke-GlintButton 'Quit'
    if (-not $app.WaitForExit(8000) -or $app.ExitCode -ne 0) { throw 'Glint did not quit cleanly.' }
}

# Single-instance forwarding is global. Never send commands to an existing user session.
$mutex = [Threading.Mutex]::new($false, 'Local\GlintDesktopE2E')
$locked = $false
$app = $null
$folder = $null
try {
    $locked = $mutex.WaitOne(0)
    if (-not $locked) { throw 'Another Glint desktop test is running.' }
    if (Get-Process -Name glint -ErrorAction SilentlyContinue) {
        throw 'Glint is already running. Quit it before running desktop E2E.'
    }
    $parent = (Get-Item -LiteralPath ([IO.Path]::GetTempPath())).FullName
    $caseFolder = Join-Path $parent "glint-e2e-$([guid]::NewGuid())"
    $folder = New-Item -ItemType Directory -Path $caseFolder
    $app = Start-GlintProcess '--show'
    Test-ResidentSession
    Test-ViewerExport
    Test-ScreenshotConflict
    Write-Output 'Glint desktop E2E passed.'
} finally {
    try {
        Stop-TestProcess $app
        if ($folder) {
            $actual = (Resolve-Path -LiteralPath $folder.FullName).ProviderPath
            if ($actual -ne $caseFolder -or $folder.Parent.FullName -ne $parent.TrimEnd('\')) {
                throw 'Unexpected E2E temporary directory.'
            }
            Remove-Item -LiteralPath $actual -Recurse -Force
        }
    } finally {
        if ($locked) { $mutex.ReleaseMutex() }
        $mutex.Dispose()
    }
}
