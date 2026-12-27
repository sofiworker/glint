# Glint brand assets · 拾光品牌素材

<img src="mark.svg" width="96" height="96" alt="Glint" />

**Twilight · 暮光** uses a tilted frame, a warm sun and two overlapping hills. Both hills share one ink color, with the distant hill at 62% opacity.

倾斜画幅内，天空用珊瑚橙，太阳用暖白，两层山影共用深靛蓝。远山以 62% 不透明度叠在天空上，不加渐变或描边。

| Sky · 天空 | Hills · 山影 | Sun · 太阳 |
| --- | --- | --- |
| `#FF754B` | `#302866` | `#FFF7DD` |

Edit [mark.svg](mark.svg) to change the artwork. Both READMEs use this SVG directly. Run the following command from the repository root with [uv](https://docs.astral.sh/uv/) to update the desktop icons.

两份 README 直接使用 [mark.svg](mark.svg)。修改图形或配色后，在仓库根目录运行以下命令，更新桌面应用与安装包使用的图标。

```sh
uv run scripts/icons.py
```

| File · 文件 | Use · 用途 |
| --- | --- |
| [icon.png](../../../crates/glint-app/assets/icon.png) | Packaging artwork · 1024 像素打包图标 |
| [window.png](../../../crates/glint-app/assets/window.png) | CPUI window and tray · 窗口、面板和托盘 |
| [glint.ico](../../../crates/glint-app/assets/glint.ico) | Windows executable and installer · Windows 程序与安装包 |

Keep the generated files with `glint-app`. Cargo builds use them directly. Refresh the [panel previews](../) after changing the artwork.

生成文件随 `glint-app` 一起维护，正常编译无需安装 Python 或 uv。更换图标后同步更新[面板预览](../)。
