# Windows x64 releases

[简体中文](../docs/zh-CN/release.md) · [Documentation](../docs/README.md)

## Build the packages

Use Windows x64, the `x86_64-pc-windows-msvc` Rust host, Visual Studio C++ Build Tools, the Windows SDK and PowerShell 7.3 or later. Run these commands from the repository root. Install the tools once. The first build needs network access for dependencies, NSIS and WiX.

```powershell
cargo install cargo-packager --locked --version 0.11.8 --debug
cargo install cargo-about --locked --version 0.9.3 --features cli --debug
./scripts/package-windows.ps1
```

The `--debug` flags apply only to the packaging tools. The [script](../scripts/package-windows.ps1) runs cargo-about with the [license configuration](licenses/about.toml) and [HTML template](licenses/about.hbs) to generate third-party notices. The [packager hook](../crates/glint-app/Cargo.toml) builds the application in Release mode.

Open `target/dist/Glint-<version>-windows-x64/`. Each package includes `LICENSE` and `THIRD-PARTY-LICENSES.html`.

| File | Use |
| --- | --- |
| `*-portable.zip` | Extract and run `glint.exe`. |
| `*-setup.exe` | Install for the current user with NSIS. |
| `*-setup.msi` | Install with Windows Installer. |
| `SHA256SUMS.txt` | Check the three package files for changes. |

## Verify locally

```powershell
$version = (cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json).packages |
    Where-Object name -eq 'glint-app' | Select-Object -ExpandProperty version
$dir = "target/dist/Glint-$version-windows-x64"
foreach ($line in Get-Content "$dir/SHA256SUMS.txt" -ErrorAction Stop) {
    $hash, $file = $line -split '  ', 2
    if ((Get-FileHash -LiteralPath "$dir/$file" -Algorithm SHA256 -ErrorAction Stop).Hash -ne $hash) {
        throw "SHA-256 mismatch for $file"
    }
    Write-Output "OK  $file"
}
```

The current packages are unsigned. Windows SmartScreen may show a warning. A matching checksum verifies the file against the supplied list. It does not authenticate the publisher.

## GitHub Actions

| Event | [Windows workflow](../.github/workflows/windows.yml) |
| --- | --- |
| Pull request | Format, check, lint and test the workspace. |
| Push to `main` or manual dispatch | Run checks and upload the `Glint-windows-x64` artifact. |
| Push a matching `v<version>` tag | Verify the packages and create a draft GitHub Release. |

The tag must match `workspace.package.version` in [Cargo.toml](../Cargo.toml). Only the draft job has write access. Publishing is manual.

## Before publishing

- Update both [English](../docs/changelog/en.md) and [Chinese](../docs/changelog/zh-CN.md) release notes. Check the draft against the actual build.
- Test the ZIP and both installers on a clean Windows machine. Check launch from the Start menu, single-instance activation, tray recovery, exit, upgrade where applicable, and removal.
- If signing is enabled, sign the application before packaging and installers before generating checksums. Recheck the final artifacts.

[CPUI packaging guide](https://cpui.io/guides/distribution/)
