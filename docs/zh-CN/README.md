<div align="center">
  <img src="../../.github/assets/brand/mark.svg" width="84" height="84" alt="" />
  <h1>拾光 · Glint</h1>
  <p><b>用 Rust 和 CPUI 构建的 Windows 常驻工具。</b></p>
  <p><a href="../../README.md">English</a> · 简体中文</p>
  <p>
    <a href="../../docs/README.md">文档</a> ·
    <a href="./release.md">构建与分发</a> ·
    <a href="../changelog/zh-CN.md">更新日志</a> ·
    <a href="./privacy.md">隐私</a>
  </p>
  <p>
    <a href="../../.github/workflows/windows.yml"><img alt="Windows x64" src="https://img.shields.io/badge/Windows-x64-1263ad?style=flat-square" /></a>
    <a href="../../Cargo.toml"><img alt="Rust 2024" src="https://img.shields.io/badge/Rust-2024-a14b2b?style=flat-square" /></a>
    <a href="../../LICENSE"><img alt="MITNC-1.0" src="https://img.shields.io/badge/License-MITNC--1.0-087f78?style=flat-square" /></a>
  </p>
</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/readme-zh-CN-dark.png" />
    <img src="../../.github/assets/readme-zh-CN-light.png" width="624" alt="拾光偏好窗口，包含外观、界面语言和系统屏幕捕获支持状态" />
  </picture>
</p>

拾光计划支持屏幕录制与剪辑、截图打码、图片查看与编辑。**当前开发版已提供常驻托盘和偏好窗口**，尚未接入实际采集、播放和编辑流程。

## 特性

- **单实例常驻**。再次启动会唤起已有窗口。关闭窗口即可回到托盘。
- **本次运行偏好**。支持简体中文和英语，外观可跟随系统或切换浅色、深色。退出应用后恢复系统默认选择。
- **屏幕捕获检测**。显示 Windows 是否支持系统捕获接口。检测过程不读取屏幕像素。

## 快速开始

在 Windows x64 上通过 [rustup](https://rustup.rs/) 安装 MSVC 版 Rust，并准备 Visual Studio C++ 构建工具和 Windows SDK。在仓库根目录运行以下命令即可打开偏好窗口。

```powershell
cargo run --locked -- --show
```

如需在本地生成便携 ZIP、NSIS 安装程序或 MSI，请阅读 [Windows 打包指南](release.md)。当前构建未签名。macOS 和 Linux 仅保留平台占位。

## 命令行

在 `glint.exe` 所在目录执行。使用源码运行时，将 `.\glint.exe` 换成 `cargo run --locked --`。

| 命令 | 行为 |
| --- | --- |
| `.\glint.exe` | 首次启动进入托盘，已有实例时打开偏好窗口。 |
| `.\glint.exe --show` | 启动时显示偏好窗口，或将已有窗口带到前台。 |
| `.\glint.exe --quit` | 退出正在运行的实例。没有实例时直接结束。 |

如果系统托盘不可用，拾光会自动打开窗口。此时关闭窗口即退出应用。

## 参与贡献

构建和测试命令见[协作指南](CONTRIBUTING.md)。事件循环、布局和翻译机制见 [CPUI 开发指南](cpui.md)。

## 许可证

本版本使用 [MIT + NO CLAUDE License (MITNC-1.0)](../../LICENSE)。第 2 条对 Anthropic 和条款中定义的其他主体保留权利。第三方依赖沿用各自许可。
