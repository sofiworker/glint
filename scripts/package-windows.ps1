#requires -Version 7.3
[CmdletBinding()]
param([string]$Tag)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Push-Location (Join-Path $PSScriptRoot '..')
try {
    if (-not $IsWindows -or (rustc -vV) -notcontains 'host: x86_64-pc-windows-msvc') {
        throw 'Packaging requires an x86_64-pc-windows-msvc host.'
    }
    $metadata = cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
    $version = ($metadata.packages | Where-Object name -eq 'glint-app').version
    if ($Tag -and $Tag -cne "v$version") {
        throw "Tag $Tag does not match Cargo version v$version."
    }

    $env:CARGO_TARGET_DIR = Join-Path $PWD 'target'
    $name = "Glint-$version-windows-x64"
    $staging = Join-Path $env:CARGO_TARGET_DIR "packaging/$([guid]::NewGuid())"
    $dist = Join-Path $env:CARGO_TARGET_DIR "dist/$name"
    New-Item -ItemType Directory -Force -Path $staging, $dist | Out-Null
    $licenses = Join-Path $env:CARGO_TARGET_DIR 'THIRD-PARTY-LICENSES.html'

    cargo fetch --locked
    cargo about generate --frozen --fail --config release/licenses/about.toml -o $licenses release/licenses/about.hbs
    if (-not (Select-String -LiteralPath $licenses -SimpleMatch '<li>cpui-icons ' -Quiet)) {
        throw 'CPUI licenses are missing.'
    }
    cargo packager --release -p glint-app --formats nsis,wix --out-dir $staging
    foreach ($extension in 'exe', 'msi') {
        $files = @(Get-ChildItem -LiteralPath $staging -File -Filter "*.$extension")
        if ($files.Count -ne 1) { throw "Expected one $extension installer." }
        Copy-Item -LiteralPath $files[0].FullName -Destination "$dist/$name-setup.$extension"
    }

    $exe = Join-Path $env:CARGO_TARGET_DIR 'release/glint.exe'
    Compress-Archive -LiteralPath $exe, $licenses, "$PWD/LICENSE" -DestinationPath "$dist/$name-portable.zip" -Force
    $checksums = foreach ($file in Get-ChildItem -LiteralPath $dist -File | Sort-Object Name) {
        if ($file.Extension -in '.exe', '.msi', '.zip') {
            $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file.FullName).Hash.ToLowerInvariant()
            "$hash  $($file.Name)"
        }
    }
    $checksums | Set-Content -LiteralPath "$dist/SHA256SUMS.txt" -Encoding ascii
    Write-Host "Glint packages: $dist"
} finally {
    Pop-Location
}
