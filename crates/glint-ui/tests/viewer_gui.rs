//! Public viewer behavior under the same offscreen host used by local checks and CI.
#![forbid(unsafe_code)]

use cpui::{App, Frame, Key, Rect, Theme, Ui};
use cpui_test::{Harness, Role, Setup};
use glint_core::image::{ImageFormat, PixelSize};
use glint_media::PixelFrame;
use glint_ui::{ImageFile, ImageRequest, ImageResult, Viewer, i18n};
use std::time::Duration;

struct Window {
    viewer: Viewer,
    request: Option<ImageRequest>,
}

impl App for Window {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if let Some(request) = self.viewer.show(ui) {
            self.request = Some(request);
        }
    }

    fn paint(&mut self, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        self.viewer.paint(tag, frame, rect);
    }
}

fn scene(setup: Setup) -> Harness<Window> {
    // Synthetic stripes cross all three floating controls without opening a user photo.
    let size = PixelSize::new(720, 440).expect("nonzero fixture dimensions");
    let mut image = PixelFrame::allocate(size).expect("the fixture fits the image budget");
    let palette = [
        [23, 42, 86, 255],
        [36, 85, 142, 255],
        [58, 153, 180, 255],
        [150, 210, 209, 255],
        [252, 213, 165, 255],
        [236, 136, 117, 255],
    ];
    for (i, pixel) in image
        .pixels_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = (i % 720, i / 720);
        *pixel = palette[((x + 2 * y) / 64) % palette.len()];
    }
    image.refresh_opacity();
    let file = ImageFile {
        path: "Coast 02.png".into(),
        format: ImageFormat::Png,
        bytes: Some(2048),
    };
    let mut viewer = Viewer::default();
    viewer.finish(Ok(ImageResult::Opened(Some(file), image)));
    let mut h = Harness::with(
        setup,
        Window {
            viewer,
            request: None,
        },
    );
    h.settle();
    h
}

fn check_buttons(h: &Harness<Window>, width: f32, height: f32) {
    let buttons = h.all(Role::Button);
    assert!(!buttons.is_empty(), "missing controls at {width}×{height}");
    for (index, button) in buttons.iter().enumerate() {
        let name = button
            .name()
            .expect("every icon button needs an accessible name");
        let r = button.rect();
        assert!(!name.is_empty());
        assert!(
            r.w >= 24.
                && r.h >= 24.
                && r.x >= 0.
                && r.y >= 0.
                && r.right() <= width
                && r.bottom() <= height,
            "{name} outside {width}×{height}: {r:?}"
        );
        for other in &buttons[..index] {
            let overlap = r.intersect(other.rect());
            assert!(
                overlap.w <= 0. || overlap.h <= 0.,
                "{name} overlaps {:?}",
                other.name()
            );
        }
    }
}

// Integration tests run in their own process and share its CPUI language.
fn locale(language: &str) -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let guard = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    i18n::translations().install();
    cpui::i18n::set_language(language);
    guard
}

#[test]
fn light_viewer_recovers_after_rapid_navigation_fails() {
    let _locale = locale("en-US");
    let mut wide = scene(Setup::new().size(720, 480).theme(Theme::light()));
    check_buttons(&wide, 720., 480.);
    #[cfg(windows)]
    wide.assert_snapshot("viewer-light");

    wide.hover(Role::Button, "Next image");
    wide.advance(Duration::from_secs(2));
    wide.settle();
    assert!(wide.find(Role::Button, "Zoom in").is_none());
    for (key, expected) in [(Key::Right, 1), (Key::Right, 2), (Key::Left, 1)] {
        wide.key(key);
        let request = wide.app.request.take().expect("navigation request");
        assert!(matches!(&request, ImageRequest::Browse(path, n)
            if path == std::path::Path::new("Coast 02.png") && *n == expected));
        wide.app.viewer.loading(&request);
    }
    wide.app
        .viewer
        .finish(Err(std::io::ErrorKind::InvalidData.into()));
    wide.frame();
    wide.get(Role::Image, "Coast 02.png");
    wide.click(Role::Button, "Next image");
    assert!(matches!(
        wide.app.request.take(),
        Some(ImageRequest::Browse(_, 1))
    ));
}

#[test]
fn dark_high_dpi_menu_fits_and_dismisses() {
    let _locale = locale("en-US");
    let mut narrow = scene(Setup::new().size(360, 260).theme(Theme::dark()).scale(1.5));
    check_buttons(&narrow, 360., 260.);
    narrow.click(Role::Button, "More actions");
    narrow.settle();
    narrow.get(Role::Button, "Flip vertically");
    let previous = narrow.get(Role::Button, "Previous image").rect();
    assert!(narrow.get(Role::Button, "Rotate right").rect().x > previous.right());
    #[cfg(windows)]
    narrow.assert_snapshot("viewer-dark-menu-150");
    assert!(!narrow.key(Key::Escape).request_close);
    narrow.settle();
    assert!(narrow.find(Role::Button, "Flip vertically").is_none());
}

#[test]
fn crop_controls_fit_and_copy_the_selected_pixels() {
    let _locale = locale("en-US");
    let mut h = scene(
        Setup::new()
            .size(720, 480)
            .theme(Theme::dark())
            .motion(false),
    );
    h.click(Role::Button, "Crop");
    h.settle();
    h.get(Role::Label, "720 × 440 px");
    h.click(Role::Button, "Square crop");
    h.move_to((360., 240.));
    h.advance(Duration::from_secs(3));
    h.settle();
    check_buttons(&h, 720., 480.);
    h.get(Role::Label, "440 × 440 px");
    #[cfg(windows)]
    h.assert_snapshot("viewer-dark-crop");
    h.resize(360, 260);
    h.settle();
    check_buttons(&h, 360., 260.);
    h.get(Role::Label, "440 × 440 px");
    h.click(Role::Button, "Apply");
    let Some(ImageRequest::Crop(source, region)) = h.app.request.take() else {
        panic!("applying the crop must dispatch a worker request");
    };
    assert_eq!((region.x, region.y), (140, 0));
    assert_eq!(region.size, PixelSize::new(440, 440).unwrap());
    let cropped = source.cropped(region).unwrap();
    h.app.viewer.finish(Ok(ImageResult::Cropped(cropped)));
    h.settle();
    h.shortcut(cpui::Shortcut::command('c'));
    let Some(ImageRequest::Copy(saved)) = h.app.request.take() else {
        panic!("copy should use the cropped photo");
    };
    assert_eq!(saved.size(), region.size);
    assert_eq!(&saved.pixels()[..4], &source.pixels()[560..564]);
}

#[test]
fn localized_fullscreen_controls_survive_the_layout_breakpoint() {
    let _locale = locale("zh-CN");
    for (width, wide) in [(360, false), (559, false), (560, true), (960, true)] {
        let mut h = scene(Setup::new().size(width, 360).scale(1.25));
        check_buttons(&h, width as f32, 360.);
        for name in ["复制图片", "图片信息"] {
            assert_eq!(
                h.find(Role::Button, name).is_some(),
                wide,
                "unexpected visibility of {name} at width {width}"
            );
        }
        let canvas = h.get(Role::Image, "Coast 02.png").rect();
        let zoom = h.get(Role::Button, "放大").rect();
        for name in ["向左旋转", "裁剪", "适应窗口", "全屏"] {
            let button = h.get(Role::Button, name).rect();
            assert_eq!(
                button.y, zoom.y,
                "unexpected {name} location at width {width}"
            );
            assert!(button.y > canvas.y + canvas.h * 0.75);
        }
        h.click(Role::Button, "全屏");
        h.settle();
        check_buttons(&h, width as f32, 360.);
        h.get(Role::Button, "退出全屏");
        h.get(Role::Button, "裁剪");
        h.get(Role::Button, "向左旋转");
        h.move_to((150., 90.));
        h.advance(Duration::from_secs(2));
        h.settle();
        assert!(h.all(Role::Button).is_empty());
        h.key(Key::Tab);
        h.settle();
        h.get(Role::Button, "下一张");
        assert!(!h.key(Key::Escape).request_close);
        h.settle();
        h.get(Role::Button, "关闭查看器");
    }
}
