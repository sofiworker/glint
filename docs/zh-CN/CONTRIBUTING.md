# 参与拾光开发

[English](../../.github/CONTRIBUTING.md) · [文档目录](../README.md)

参阅 [Git 规范](../development/git-conventions.md) 和[本地钩子配置](../development/git-conventions.md#local-checks)。另有 [Git 离线资料](../references/git/README.md)。

## 复现问题

请提供 Windows 版本、拾光版本或提交号、启动命令和最短复现步骤，并分别说明预期和实际结果。布局问题请补充显示缩放、窗口大小、语言和主题。分享附件前请按[隐私说明](privacy.md)清理敏感信息。

## 本地构建

准备 [rustup](https://rustup.rs/)、Visual Studio C++ 构建工具和 Windows SDK，使用 x64 MSVC 工具链。[工具链配置](../../rust-toolchain.toml)选择稳定版 Rust、rustfmt 和 Clippy。在仓库根目录运行以下命令。

```powershell
cargo run --locked -- --show
```

## 目录分工

| 包 | 职责 |
| --- | --- |
| [glint-app](../../crates/glint-app/src/main.rs) | 构建 `glint.exe`，管理托盘和单实例，协调面板与系统接口。 |
| [glint-core](../../crates/glint-core/src/lib.rs) | 定义像素尺寸和剪辑区间，不依赖系统或 UI。 |
| [glint-media](../../crates/glint-media/src/lib.rs) | 使用安全 Rust 解码静态图、处理像素和编码 PNG 副本。 |
| [glint-plugin-api](../../crates/glint-plugin-api/src/lib.rs) | 定义共享插件能力族、功能项和元数据校验，不加载插件代码。 |
| [glint-ui](../../crates/glint-ui/src/lib.rs) | 负责 CPUI 面板、主题、本地化和界面测试。 |
| [glint-platform](../../crates/glint-platform/src/lib.rs) | 封装原生系统接口，明确返回平台不支持的情况。 |

动手前阅读 [Rust 开发规范目录](development/README.md)和 [CPUI 接入指南](cpui.md)。提交评审时按[评审清单](../development/review.md)记录验证范围。

## 评审前检查

改完代码即可运行 `./scripts/test-local.ps1`，无需等到提交。脚本先跑工作区测试，在 Windows 上还会打开真实的拾光窗口。请先退出已有的拾光实例。单独运行桌面端到端测试用 `./e2e/run.ps1`，离屏 GUI 测试用 `./scripts/test-gui.ps1`。Codex Stop 和 Git 提交前钩子的启用方式见[本地验证](../development/testing.md#local-verification)。

```powershell
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --all-targets --locked
cargo test --workspace --doc --locked
cargo doc --workspace --no-deps --locked
```

修改桌面交互时，无参数启动拾光，打开偏好窗口，关闭窗口后再次启动。确认只有一个常驻进程，且「退出」可以结束进程。分发变更按 [Windows 发布指南](release.md)单独验证。

提交 Pull Request 时说明行为变化、实测步骤以及未覆盖的平台。用户可见的变化同步到[中英文文档](../README.md)和[未发布记录](../changelog/zh-CN.md)。
