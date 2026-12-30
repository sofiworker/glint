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
