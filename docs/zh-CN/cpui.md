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

## 截图选区

在 Windows 上，常驻实例通过 CPUI Desktop 注册 `Alt+A`。注册成功后，偏好面板和托盘菜单才会显示组合键。两个入口和 `--screenshot` 使用同一条截图流程。[应用层](../../crates/glint-app/src/screenshot.rs)在后台冻结各桌面源后才创建选区窗口。[选区视图](../../crates/glint-ui/src/screenshot.rs)在无边框窗口之间共享物理像素选区，预览可见窗口边界，绘制遮罩和缩放手柄。工具栏只显示在选区面积最大的屏幕上。[工具栏](../../crates/glint-ui/src/screenshot/toolbar.rs)提供标注工具、颜色、撤销、重做、保存和复制，拖动绘制期间自动隐藏。点击「编辑」、在画布上按 Enter，或在未启用绘制工具时双击选区，可将结果送入查看器。右键单击或按 Esc 会先放弃未完成的标注，再次操作则取消截图。关闭任一选区窗口也会取消截图。

选区预览和后台按原始分辨率分块合成使用[同一套绘制代码](../../crates/glint-ui/src/screenshot/paint.rs)。直接复制和保存使用合并标注后的选区。CPUI 负责原生文件对话框。截图工作线程通过 [Windows 剪贴板接口](../../crates/glint-platform/src/windows/clipboard.rs) 提交 PNG 和 DIBV5，收到成功回执后关闭选区。剪贴板被占用时保留选区和标注供重试。替换未保存的图片或正在裁剪的内容前会弹出 CPUI 确认框。查看器直接接收合成帧，不经过文件或剪贴板。详见[屏幕映射与限制（英文）](../development/screenshot-capture.md)。

「录制选区」接受单屏无标注的区域。拾光先关闭冻结窗口，再请求 Windows 将[悬浮控制栏](../../crates/glint-ui/src/recording.rs)排除在采集画面之外。开始、暂停、继续、停止和回放均由用户触发。工作线程在状态变化和文件写入完成时唤醒 CPUI。详见[录屏说明（英文）](../development/screen-recording.md)。

## 图片查看器

Glint 通过 [`custom_area`](https://cpui.io/components/custom-area/) 和 `App::paint` 绘制图片。CPUI 0.4.3 的 [`Frame::pixels` 和 `pixels_scaled`](https://github.com/DEEIX-AI/cpui/blob/1ae45c625a4f63c00e7c4814a406711393dda7bc/crates/cpui-render/src/draw/frame.rs#L408-L450) 接收紧密排列、Alpha 未预乘的 RGBA8 像素。[`Bitmap::from_png`](https://github.com/DEEIX-AI/cpui/blob/1ae45c625a4f63c00e7c4814a406711393dda7bc/crates/cpui/src/ui/image.rs#L69-L96) 可以解码灰度 PNG，所得位图仍为 RGBA8。详见[输入验证与扩展提案（英文）](../development/image-pipeline.md#cpui-043-and-extension-options)。

Windows 默认构建已启用 sdl3。SDL 在离屏软件表面上绘制图片区域和定时视频帧。图片输出复制到显示缓存，视频输出在 CPUI 绘制回调期间同步借用。CPUI 在媒体、棋盘格背景和控件之间完成合成。原尺寸的 Gray8、RGB8 和 RGBA8 区域直接交给 SDL，缩小采样仍由后台任务完成。若视频表面创建、上传或读取失败，后台任务会将最近一帧已验证的 I420/NV12 转成 RGBA8 缓存，由 CPUI 继续绘制。关闭查看器时会释放视频帧和缓存。编辑和导出继续使用原始像素。--no-default-features 可保留仅图片的 CPUI 参考路径，用于诊断。

[独立渲染实验（英文）](../development/media-surface.md#presenter-feasibility-check)在软件渲染器和 D3D11 上验证了静态图片、连续 RGBA8 帧与 NV12 帧。[子窗口实验（英文）](../development/media-surface.md#cpui-composition-and-input)说明了在半透明控件下直接显示 SDL 内容仍需解决的图层合成问题。

[CPUI 外部媒体图层提案（英文）](../development/cpui-external-media-layer.md)是本地草稿，包含最小复现步骤、范围和验收条件。尚未向上游提交 Issue 或 PR。

[图片信息面板](../../crates/glint-ui/src/viewer/info.rs)使用 CPUI 的侧边面板、滚动区域和可选择文本。按 Ctrl + I 打开，按 Esc 优先关闭面板，保留全屏或窗口状态。后台任务提供识别出的格式、像素布局、色彩配置处理状态和可读取的文件大小，界面直接读取当前尺寸和已缓存的透明度检测结果。翻转与旋转共用后台任务，翻转后保持缩放与平移位置。

[导出控件](../../crates/glint-ui/src/viewer/export.rs)使用 CPUI 原生保存对话框，并保留当时的图片快照。按 Ctrl + S 或选择「另存为 PNG 副本」均可保存。查看器通过 `Ui::request_close` 请求关闭，让桌面层等待已确认的写入完成。

[任务模块](../../crates/glint-app/src/task.rs)在首次处理图片时启动 Tokio，结果就绪后唤醒 CPUI。关闭查看器时取消接收结果，稍后完成的解码不会覆盖重新打开的窗口。队列上限和取消策略见[并发与退出规范](../development/concurrency.md#resident-image-tasks)。

[图片操作](../../crates/glint-ui/src/viewer/actions.rs)将用户指令交给[图片工作线程](../../crates/glint-app/src/loader.rs)。CPUI 在界面线程与系统剪贴板交换图片，工作线程借助已有的 `cpui-render` PNG 模块编码或解码像素。该模块在 0.4.3 版中公开可用，但未在 Rustdoc 展示。升级 CPUI 时需核对接口、尺寸上限和透明度往返测试。CPUI 不返回系统剪贴板的写入结果。

[查看器](../../crates/glint-ui/src/viewer.rs)将文件操作放在可拖动的标题栏，向左旋转、裁剪、缩放、适应窗口和全屏放在底部工具栏。工具栏在鼠标悬停时保持可见，移开并空闲 1.6 秒后淡出，移动指针或按 Tab 可唤回。通过键盘或辅助功能操作缩放、适应窗口和全屏控件时，即使指针没有移动，工具栏也会重新计时。缩小时按物理像素确定目标尺寸，优先复用匹配的 JPEG 预览。后台对符合条件的 RGBA8 图片使用 CPUI 滤波，将其他格式的像素直接转换成目标尺寸的[显示图像](../../crates/glint-media/src/display.rs)。放大这些图片时，只转换可见区域并在四周为平移预留少量像素。[动效模块](../../crates/glint-ui/src/motion.rs)负责缩放过渡和工具栏的空闲计时。每次打开查看器窗口时读取 Windows 动画偏好。

[悬浮控件](../../crates/glint-ui/src/viewer/actions.rs)使用当前窗口的背景色，不透明度为 94%，边框和图标颜色也跟随窗口主题。翻页按钮和编辑工具栏共用这一样式。

[裁剪画布](../../crates/glint-ui/src/viewer/crop.rs)用原图像素记录非空选区，与普通画布共用缩图缓存和像素对齐方式，并在图片下方留出操作空间。取消裁剪会恢复先前的视图。应用时，后台任务接收选区和原始像素缓冲区，由[多媒体模块](../../crates/glint-media/src/frame.rs)校验边界并逐行复制选中的像素。

运行 `cargo test --locked --release --workspace --lib zoom_cost -- --ignored --nocapture`，在 1920 × 1080 的离屏窗口中对比 4K 和 8K 图片。[测试](../../crates/glint-ui/src/viewer/tests.rs)先预热一轮，再以模拟的 60 Hz 时钟为每张图测量 96 帧缩放，随后在 100% 倍率下测量 96 次拖动。计时包含离屏快照，不含解码、桌面合成和显示延迟。

## 修改文案与测试

在[英文资源](../../crates/glint-ui/locales/en-US.ftl)和[简体中文资源](../../crates/glint-ui/locales/zh-CN.ftl)中同步消息 ID 和变量。[i18n.rs](../../crates/glint-ui/src/i18n.rs) 首先注册英语作为回退语言。切换语言时同步窗口标题及托盘菜单。

```powershell
cargo test --locked -p glint-ui --lib
cargo run --locked -p glint-platform --example capture_support
```

第一条命令检查 Fluent 资源，并通过 `cpui-test` 按无障碍角色与名称操作面板。第二条命令查询本机 Windows 接口。真实托盘按[桌面验证步骤](CONTRIBUTING.md)单独检查。

[入门指南](https://cpui.io/zh-cn/guides/guide/) · [布局](https://cpui.io/zh-cn/guides/layout/) · [桌面集成](https://cpui.io/zh-cn/guides/desktop/) · [测试](https://cpui.io/zh-cn/guides/testing/)
