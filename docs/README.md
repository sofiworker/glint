# Glint documentation · 拾光文档

[English home](../README.md) · [简体中文首页](zh-CN/README.md)

| Topic · 主题 | English | 简体中文 |
| --- | --- | --- |
| Run Glint · 启动与命令行 | [Getting started](../README.md) | [快速开始](zh-CN/README.md) |
| Data handling · 数据处理 | [Privacy](privacy.md) | [隐私说明](zh-CN/privacy.md) |
| Version history · 版本记录 | [Changelog](changelog/en.md) | [更新日志](changelog/zh-CN.md) |
| Build and test · 构建与测试 | [Contributing](../.github/CONTRIBUTING.md) | [协作指南](zh-CN/CONTRIBUTING.md) |
| Rust · 工程规范 | [Development standards](development/README.md) | [开发规范与评审目录](zh-CN/development/README.md) |
| Media · 多媒体 | [Media architecture and native plugin proposal](development/media-plugins.md) | [多媒体架构与原生插件提案（英文）](development/media-plugins.md) |
| Plugins · 插件系统 | [Unified plugin system](development/plugin-system.md) | [统一插件系统（英文）](development/plugin-system.md) |
| Image viewer · 图片查看器 | [On-demand image decoding and display proposal](development/image-pipeline.md) | [图片按需解码与显示提案（英文）](development/image-pipeline.md) |
| Rendering · 媒体渲染 | [Media surface design](development/media-surface.md) | [媒体渲染区域设计（英文）](development/media-surface.md) |
| CPUI · External media · 外部媒体图层 | [External media layer proposal](development/cpui-external-media-layer.md) | [CPUI 外部媒体图层提案（英文）](development/cpui-external-media-layer.md) |
| Screenshot · 截图采集与选区 | [Screenshot capture and selection](development/screenshot-capture.md) | [截图采集与选区（英文）](development/screenshot-capture.md) |
| Recording · 选区录屏 | [Region recording](development/screen-recording.md) | [选区录屏（英文）](development/screen-recording.md) |
| References · 上游资料 | [Reference copies](references/README.md) | [离线原文与许可](references/README.md) |
| Interface · 界面开发 | [CPUI integration](cpui.md) | [CPUI 接入](zh-CN/cpui.md) |
| Design · 设计调研 | [Desktop design references](references/design.md) | [桌面设计资料与建议（英文）](references/design.md) |
| Distribution · 打包与发布 | [Windows release guide](../release/README.md) | [Windows 发布指南](zh-CN/release.md) |

## Maintaining the docs · 文档维护

Keep engineering requirements in English Markdown under [development](development/README.md). The [Chinese index](zh-CN/development/README.md) links to the same chapters. See [AGENTS.md](../AGENTS.md) for required reading.

- Keep the root README in English and its Simplified Chinese counterpart in `docs/zh-CN/`. Link both ways. Add new topics to the table above.
- Keep instructions close to their source. Link to the package manifest for versions, the workflow for CI and the license for terms.
- Record user-visible changes under **Unreleased** in both changelogs. Add the version and date when a release is published. Keep planned work separate.
- Refresh the light and dark previews in [the README assets directory](../.github/assets/) when the panel changes. Check both languages and relative links on GitHub.

中英文入口互相链接，新主题加入上表。改动时按下表同步对应页面，检查文件路径大小写、两种语言的命令及浅深色预览。用户可见变更先写入两份更新日志的「未发布」区，正式发布后再填写版本与日期。计划中的功能只在介绍中标明。

| 变更 | 同步内容 | 核对依据 |
| --- | --- | --- |
| 启动参数、托盘行为 | 两份 README、更新日志 | [桌面入口](../crates/glint-app/src/desktop.rs) |
| 界面文案、布局、图标 | CPUI 指南、对应语言的浅深色预览 | [面板](../crates/glint-ui/src/panel.rs) 与 [Fluent 资源](../crates/glint-ui/locales/) |
| 采集、存储、日志、网络 | 隐私说明、更新日志 | [平台接口](../crates/glint-platform/src/lib.rs) 和调用方 |
| 版本、打包、签名 | 发布指南、更新日志 | [工作区版本](../Cargo.toml)、[应用配置](../crates/glint-app/Cargo.toml)、[打包脚本](../scripts/package-windows.ps1)、[工作流](../.github/workflows/windows.yml) |
