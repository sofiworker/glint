# Windows x64 发布指南

[English](../../release/README.md) · [文档目录](../README.md)

## 构建安装包

在 Windows x64 上准备 `x86_64-pc-windows-msvc` Rust 工具链、Visual Studio C++ 构建工具、Windows SDK 和 PowerShell 7.3 或更高版本。从仓库根目录运行以下命令。工具只需安装一次，首次构建需要联网获取依赖、NSIS 和 WiX。

```powershell
cargo install cargo-packager --locked --version 0.11.8 --debug
cargo install cargo-about --locked --version 0.9.3 --features cli --debug
./scripts/package-windows.ps1
```

`--debug` 只用于安装打包工具。[打包脚本](../../scripts/package-windows.ps1)调用 cargo-about，根据[许可配置](../../release/licenses/about.toml)和 [HTML 模板](../../release/licenses/about.hbs)生成第三方许可清单。[打包前命令](../../crates/glint-app/Cargo.toml)以 Release 模式构建应用。

产物位于 `target/dist/Glint-<版本>-windows-x64/`。三个软件包都含有 `LICENSE` 和 `THIRD-PARTY-LICENSES.html`。

| 文件 | 用途 |
| --- | --- |
| `*-portable.zip` | 解压后运行 `glint.exe`。 |
| `*-setup.exe` | 使用 NSIS 为当前用户安装。 |
| `*-setup.msi` | 使用 Windows Installer 安装。 |
| `SHA256SUMS.txt` | 核对三个软件包的文件内容。 |

## 本地校验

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

当前软件包未签名，Windows SmartScreen 可能显示警告。校验值一致表示文件和清单匹配，无法据此确认发布者身份。

## GitHub Actions

| 触发条件 | [Windows 工作流](../../.github/workflows/windows.yml) |
| --- | --- |
| Pull Request | 执行格式、编译、Clippy 和工作区测试。 |
| 推送到 `main` 或手动运行 | 检查通过后上传 `Glint-windows-x64` 构建产物。 |
| 推送匹配的 `v<版本>` 标签 | 校验软件包并创建 GitHub Release 草稿。 |

标签必须与 [Cargo.toml](../../Cargo.toml) 的 `workspace.package.version` 一致。只有草稿任务拥有写权限，正式发布由维护者手动完成。

## 发布前检查

- 同步[英文](../changelog/en.md)和[中文](../changelog/zh-CN.md)更新日志，对照实际构建审核草稿。
- 在干净的 Windows 环境分别试用便携包和两个安装包。检查开始菜单启动、单实例唤起、托盘恢复、退出、适用时的升级以及卸载。
- 启用签名后，在打包前签署应用，在生成校验值前签署安装包，再次核对最终文件。

[CPUI 打包与分发指南](https://cpui.io/zh-cn/guides/distribution/)
