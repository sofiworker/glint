# CPUI 接入指南

[English](../cpui.md) · [文档目录](../README.md)

## 从启动到打开窗口

1. [main.rs](../../crates/glint-app/src/main.rs) 启动桌面应用。Windows Release 构建使用图形界面子系统。
2. [desktop.rs](../../crates/glint-app/src/desktop.rs) 先获取单实例，再启动 CPUI。单实例、托盘与[打包配置](../../crates/glint-app/Cargo.toml)共用标识 `io.github.sofiworker.glint`。
3. `run_in_background` 启动时不创建窗口。`App::update` 创建托盘并注册唤醒器。托盘事件或二次启动可以唤起面板，无需轮询。
4. 打开面板时查询系统能力。关闭面板会释放窗口资源，托盘可用时进程继续常驻。

## 修改面板

[panel.rs](../../crates/glint-ui/src/panel.rs) 把本次运行的偏好保存在应用状态中。CPUI 在一帧内可能多次计算布局，系统查询应放在绘制回调之外。

设置容器的可用宽度达到 360 个逻辑像素时，标签与控件横排。低于该值时，标签移到控件上方。只有正文区域滚动，底部退出操作保持可见。

优先使用 CPUI 主题颜色和带名称的控件。浅色、深色强调色在 `Panel::options` 设置。操作图标使用 `cpui-icons`。修改品牌图形后，按[品牌素材说明](../../.github/assets/brand/README.md)重新生成[应用图标](../../crates/glint-app/assets/)。

## 修改文案与测试

在[英文资源](../../crates/glint-ui/locales/en-US.ftl)和[简体中文资源](../../crates/glint-ui/locales/zh-CN.ftl)中同步消息 ID 和变量。[i18n.rs](../../crates/glint-ui/src/i18n.rs) 首先注册英语作为回退语言。切换语言时同步窗口标题及托盘菜单。

```powershell
cargo test --locked -p glint-ui --lib
cargo run --locked -p glint-platform --example capture_support
```

第一条命令检查 Fluent 资源，并通过 `cpui-test` 按无障碍角色与名称操作面板。第二条命令查询本机 Windows 接口。真实托盘按[桌面验证步骤](CONTRIBUTING.md)单独检查。

[入门指南](https://cpui.io/zh-cn/guides/guide/) · [布局](https://cpui.io/zh-cn/guides/layout/) · [桌面集成](https://cpui.io/zh-cn/guides/desktop/) · [测试](https://cpui.io/zh-cn/guides/testing/)
