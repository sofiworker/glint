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

拾光计划提供屏幕录制与剪辑、截图打码、图片查看与编辑。**媒体查看器已支持打开 PNG、JPEG、BMP、GIF、WebP、TIFF、ICO、QOI、MP4、MOV、MKV、WebM、AVI、OGV 和 WMV。图片保留信息查看、旋转、裁剪、翻转和另存为 PNG 副本，视频支持暂停、继续、重播、前进或后退一秒、全屏和关闭取消。**截图采集、打码、音频同步、长时间播放指标和导出仍在开发中。

## 特性

- **单实例常驻**。再次启动会唤起已有窗口。关闭窗口即可回到托盘。
- **本次运行偏好**。支持简体中文和英语，外观可跟随系统或切换浅色、深色。退出应用后恢复系统默认选择。
- **媒体查看器**。可通过文件选择器、命令行、拖放或托盘打开图片和本地视频。图片支持围绕指针缩放、平移和编辑，视频支持暂停、继续、重播、一秒定位和全屏。悬浮工具栏在空闲时淡出，按 F11 进入全屏，按 Esc 退出全屏。
- **屏幕捕获检测**。显示 Windows 是否支持系统捕获接口。检测过程不读取屏幕像素。

## 图片操作

标题栏保留打开、另存为 PNG 副本和更多操作，宽窗口还会显示复制和图片信息。底部工具栏分为三组，依次为向左旋转和裁剪、缩放、适应窗口和全屏。鼠标悬停时工具栏保持可见，移开并空闲 1.6 秒后淡出。

点击箭头或按左右方向键，可在同一目录中受支持的图片间切换。所有窗口和全屏模式下，箭头都位于画布左右两侧的中间。鼠标停在箭头上时可连续点击，底部工具栏仍会自动淡出。文件名中的数字按数值排序，首尾循环。切图时可连续按键改变目标。大幅 JPEG 可先显示预览，原图加载完成后才能编辑。

动态 GIF 和 WebP 以静态图打开，TIFF 显示第一页。**图片信息**会显示编辑时的像素格式和色彩配置处理方式。编辑和另存 PNG 副本会保留解码后的灰度或 RGB 通道、透明度以及 8 位或 16 位精度。支持的 RGB 色彩配置会转换为 sRGB，其余图片按 sRGB 处理。显示和剪贴板使用 8 位 RGBA。

| 快捷键 | 操作 |
| --- | --- |
| ← / → | 上一张或下一张 |
| Shift + ← / →，↑ / ↓ | 放大后水平或垂直平移 |
| Ctrl + R / Ctrl + Shift + R | 向右或向左旋转 90° |
| Ctrl + Shift + C | 进入裁剪，按 Enter 应用或按 Esc 取消 |
| Ctrl + Shift + H / Ctrl + Shift + V | 水平翻转或垂直翻转 |
| Ctrl + I | 查看图片信息，按 Esc 关闭面板 |
| Ctrl + S | 将编辑后的图片另存为 PNG 副本 |
| Ctrl + C | 按当前像素尺寸复制编辑后的图片 |
| Ctrl + V | 在查看器或偏好窗口打开剪贴板图片 |
| Ctrl + 0 / Ctrl + 1 | 适应窗口或按 100% 显示 |

图片信息面板显示来源格式、当前像素尺寸、是否含透明像素以及解码后的像素内存占用。打开本地文件时，还会显示所在文件夹和可读取的文件大小。

点击**裁剪**后，在图片上拖动框选区域，或点击 **1:1** 选取居中的正方形。拖动边线或四角可调整大小，拖动选区内部可移动选区。方向键每次移动一个像素，按住 Shift 再按方向键可微调右边或下边。工具栏会实时显示选区的实际像素尺寸。

旋转、裁剪和翻转只在内存中生效，切图或关闭窗口后重置。要保留结果，按 **Ctrl + S** 并选择新文件名。省略扩展名时会自动补上 `.png`，已有文件不会被覆盖。从托盘粘贴的图片也可以保存。确认保存后，关闭查看器或退出应用会等待写入完成。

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
| `.\glint.exe --open` | 在图片查看器中打开系统文件选择器。 |
| `.\glint.exe photo.png` | 打开图片，相对路径以启动目录为准。 |

如果系统托盘不可用，拾光会自动打开窗口。此时关闭窗口即退出应用。

## 参与贡献

构建和测试命令见[协作指南](CONTRIBUTING.md)。事件循环、布局和翻译机制见 [CPUI 开发指南](cpui.md)。

## 许可证

本版本使用 [MIT + NO CLAUDE License (MITNC-1.0)](../../LICENSE)。第 2 条对 Anthropic 和条款中定义的其他主体保留权利。第三方依赖沿用各自许可。
