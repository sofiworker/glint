use super::*;
use cpui_test::{Harness, Role, Setup};
use glint_core::image::PixelSize;
use std::time::Duration;

impl cpui::App for Viewer {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let _ = self.show(ui);
    }

    fn paint(&mut self, _: u32, frame: &mut Frame<'_>, rect: Rect) {
        Viewer::paint(self, IMAGE_VIEW_TAG, frame, rect);
    }
}

fn file(name: &str) -> Option<ImageFile> {
    Some(ImageFile {
        path: name.into(),
        format: ImageFormat::Png,
        bytes: Some(1536),
    })
}

fn viewer(motion: bool) -> Harness<Viewer> {
    let mut viewer = Viewer::default();
    let mut image = PixelFrame::allocate(PixelSize::new(1600, 900).unwrap()).unwrap();
    image.refresh_opacity();
    viewer.finish(Ok(ImageResult::Opened(file("example.png"), image)));
    let mut h = Harness::with(Setup::new().size(800, 600).motion(motion), viewer);
    h.frame();
    h
}

struct Commands {
    viewer: Viewer,
    request: Option<ImageRequest>,
    clipboard: Option<cpui::ClipboardImage>,
}

impl cpui::App for Commands {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        // The offscreen host returns clipboard writes in FrameOutput without applying them.
        if let Some(clip) = &self.clipboard {
            ui.copy_image(clip.clone());
        }
        if let Some(request) = self.viewer.show(ui) {
            self.request = Some(request);
        }
    }
}

#[test]
fn information_sheet_shows_file_details_and_escape_only_dismisses_the_sheet() {
    let _locale = i18n::test_locale("en-US");
    let mut h = viewer(true);
    h.key(Key::F11);
    h.shortcut(Shortcut::command('i'));
    h.settle();
    for text in ["1600 × 900 px", "1.5 KiB", "5.5 MiB", "Yes"] {
        h.get(Role::Label, text);
    }
    h.get(Role::Button, "Done");
    assert!(h.shortcut(Shortcut::command('s')).file_dialog.is_none());
    assert!(!h.key(Key::Escape).request_close);
    h.settle();
    assert!(h.app.fullscreen);
    assert!(h.find(Role::Button, "Done").is_none());
}

#[test]
fn screenshot_has_no_file_or_encoded_format_and_keeps_its_editable_pixels() {
    let _locale = i18n::test_locale("en-US");
    let mut h = viewer(false);
    let mut image = PixelFrame::from_pixels(
        PixelSize::new(48, 31).unwrap(),
        [120, 30, 50, 255].repeat(48 * 31),
    )
    .unwrap();
    image.refresh_opacity();
    let original = image.pixels().as_ptr();
    h.app.open_screenshot(image);
    h.settle();
    h.get(Role::Image, "Screenshot");
    assert_eq!(
        h.app.photo.as_ref().unwrap().image.pixels().as_ptr(),
        original
    );
    assert!(h.find(Role::Button, "Next image").is_none());
    h.shortcut(Shortcut::command('i'));
    h.settle();
    h.get(Role::Label, "48 × 31 px");
    h.get(Role::Label, "RGBA8");
    assert!(h.find(Role::Label, "File size").is_none());
    assert!(h.find(Role::Label, "PNG").is_none());
    h.click(Role::Button, "Done");
    h.settle();
    h.click(Role::Button, "Crop");
    h.get(Role::Button, "Apply");
}

#[test]
fn screenshot_confirmation_preserves_the_current_image_and_crop_until_replaced() {
    let _locale = i18n::test_locale("en-US");
    let mut h = viewer(false);
    let frame = || PixelFrame::allocate(PixelSize::new(32, 15).unwrap()).unwrap();
    let original = Arc::clone(&h.app.photo.as_ref().unwrap().image);
    h.click(Role::Button, "Crop");
    h.settle();
    h.app.open_screenshot(frame());
    h.settle();
    h.get(Role::Button, "Keep current");
    assert!(h.app.awaiting_screenshot_decision());
    assert!(!h.key(Key::Escape).request_close);
    h.settle();
    assert!(!h.app.awaiting_screenshot_decision());
    assert!(Arc::ptr_eq(&original, &h.app.photo.as_ref().unwrap().image));
    assert!(h.app.crop.is_some());
    h.click(Role::Button, "Cancel");
    h.settle();
    h.app.finish(Ok(ImageResult::Rotated(frame())));
    let edited = Arc::clone(&h.app.photo.as_ref().unwrap().image);
    h.app.open_screenshot(frame());
    h.settle();
    h.click(Role::Button, "Keep current");
    h.settle();
    assert!(Arc::ptr_eq(&edited, &h.app.photo.as_ref().unwrap().image));
    let next = frame();
    let pixels = next.pixels().as_ptr();
    h.app.open_screenshot(next);
    h.settle();
    h.click(Role::Button, "Replace");
    h.settle();
    assert!(!h.app.awaiting_screenshot_decision());
    h.get(Role::Image, "Screenshot");
    assert_eq!(
        h.app.photo.as_ref().unwrap().image.pixels().as_ptr(),
        pixels
    );
}

#[test]
fn screenshot_guard_clears_only_after_the_current_pixels_were_saved() {
    let _locale = i18n::test_locale("zh-CN");
    let mut h = viewer(false);
    let frame = || PixelFrame::allocate(PixelSize::new(32, 15).unwrap()).unwrap();
    let begin_save = |h: &mut Harness<Viewer>| {
        h.shortcut(Shortcut::command('s')).file_dialog.unwrap();
        h.app
            .export
            .chosen(FileDialogOutcome::Chosen(&["snapshot.png".into()]));
        h.app.take_export().unwrap();
    };
    h.app.open_screenshot(frame());
    h.resize(360, 260);
    h.settle();
    begin_save(&mut h);
    h.app
        .finish_export(Err(io::ErrorKind::AlreadyExists.into()));
    h.settle();
    h.app.open_screenshot(frame());
    h.settle();
    for name in ["保留当前图片", "替换"] {
        let rect = h.get(Role::Button, name).rect();
        assert!(rect.x >= 0. && rect.y >= 0. && rect.right() <= 360. && rect.bottom() <= 260.);
    }
    h.click(Role::Button, "保留当前图片");
    h.settle();
    begin_save(&mut h);
    h.app.finish(Ok(ImageResult::Flipped(frame())));
    h.app.finish_export(Ok(()));
    h.settle();
    h.app.open_screenshot(frame());
    h.settle();
    h.click(Role::Button, "保留当前图片");
    h.settle();
    begin_save(&mut h);
    h.app.finish_export(Ok(()));
    h.settle();
    h.app.open_screenshot(frame());
    h.settle();
    assert!(!h.app.awaiting_screenshot_decision());
    assert!(h.find(Role::Button, "替换").is_none());
    assert!(h.app.photo.as_ref().unwrap().unsaved);
}

#[test]
fn clipboard_info_at_minimum_size_has_no_file_details() {
    let _locale = i18n::test_locale("zh-CN");
    let mut h = viewer(false);
    h.app.finish(Ok(ImageResult::Opened(
        None,
        PixelFrame::allocate(PixelSize::new(9, 3).unwrap()).unwrap(),
    )));
    h.resize(360, 260);
    h.settle();
    h.click(Role::Button, "更多操作");
    h.click(Role::Button, "图片信息");
    h.settle();
    assert!(h.find(Role::Label, "文件大小").is_none());
    let done = h.get(Role::Button, "完成").rect();
    assert!(done.y >= 0. && done.y + done.h <= 260.);
    h.click(Role::Button, "完成");
    h.settle();
    assert!(h.find(Role::Button, "完成").is_none());
}

#[test]
fn crop_drag_resize_and_keyboard_adjustment_use_source_pixels() {
    let _locale = i18n::test_locale("en-US");
    let app = Commands {
        viewer: viewer(false).app,
        request: None,
        clipboard: None,
    };
    let mut h = Harness::with(Setup::new().size(832, 600).scale(1.5).motion(false), app);
    h.settle();
    h.click(Role::Button, "Crop");
    h.settle();
    assert!(h.find(Role::Button, "Next image").is_none());
    assert!(h.shortcut(Shortcut::command('s')).file_dialog.is_none());
    h.shortcut(Shortcut::command('r'));
    // An 800 × 450 logical preview of the 1600 × 900 source starts at (16, 67.33).
    let preview = h.app.viewer.take_resize().unwrap();
    assert_eq!(preview.size, PixelSize::new(1200, 675).unwrap());
    h.app
        .viewer
        .finish_resize(&preview, PixelFrame::allocate(preview.size).unwrap());
    h.press_at((20., 100.));
    h.release_at((20., 100.));
    h.settle();
    h.get(Role::Label, "1600 × 900 px");
    h.drag_at((616., 367.33), (216., 167.33));
    h.settle();
    h.get(Role::Label, "800 × 400 px");
    h.drag_at((216., 167.33), (196., 147.33));
    h.settle();
    h.get(Role::Label, "840 × 440 px");
    h.drag_at((400., 250.), (830., 590.));
    h.settle();
    h.key(Key::Left);
    h.shortcut(Shortcut::new(Key::Up).shift());
    assert!(h.app.request.is_none());
    h.key(Key::Enter);
    let Some(ImageRequest::Crop(source, region)) = h.app.request.take() else {
        panic!("Enter should apply the crop");
    };
    assert_eq!((region.x, region.y), (759, 460));
    assert!(Arc::ptr_eq(&source, &preview.source));
    assert_eq!(region.size, PixelSize::new(840, 439).unwrap());
    h.app
        .viewer
        .finish(Ok(ImageResult::Cropped(source.cropped(region).unwrap())));
    h.settle();
    h.shortcut(Shortcut::command('s'));
    h.app
        .viewer
        .export
        .chosen(FileDialogOutcome::Chosen(&["out.png".into()]));
    let (_, edited) = h.app.viewer.take_export().unwrap();
    assert_eq!(edited.size(), region.size);
    assert_eq!(source.size(), PixelSize::new(1600, 900).unwrap());
}

#[test]
fn cancelling_crop_restores_zoom_and_keeps_fullscreen() {
    let _locale = i18n::test_locale("zh-CN");
    let mut h = viewer(false);
    h.key(Key::F11);
    h.shortcut(Shortcut::command('1'));
    h.settle();
    let before = h.app.photo.as_ref().unwrap().zoom.target();
    h.shortcut(Shortcut::command('c').shift());
    h.settle();
    h.click(Role::Button, "正方形裁剪");
    h.settle();
    h.get(Role::Label, "900 × 900 px");
    h.click(Role::Button, "重置裁剪");
    h.settle();
    h.get(Role::Label, "1600 × 900 px");
    assert!(!h.key(Key::Escape).request_close);
    h.settle();
    assert!(h.app.fullscreen);
    assert_eq!(before, h.app.photo.as_ref().unwrap().zoom.target());
    h.click(Role::Button, "裁剪");
    h.settle();
    h.click(Role::Button, "取消");
    h.settle();
    h.get(Role::Button, "退出全屏");
    assert!(h.app.crop.is_none());
}

#[test]
fn flip_actions_preserve_zoom_and_send_the_new_pixels_to_copy_and_save() {
    let _locale = i18n::test_locale("en-US");
    let app = Commands {
        viewer: viewer(false).app,
        request: None,
        clipboard: None,
    };
    let mut h = Harness::with(Setup::new().size(800, 600), app);
    h.shortcut(Shortcut::command('1'));
    h.settle();
    h.click(Role::Button, "More actions");
    h.click(Role::Button, "Flip horizontally");
    let Some(ImageRequest::Flip(source, Flip::Horizontal)) = h.app.request.take() else {
        panic!()
    };
    h.app.viewer.finish(Ok(ImageResult::Flipped(
        source.flipped(Flip::Horizontal).unwrap(),
    )));
    h.settle();
    h.get(Role::Button, "100%");
    h.shortcut(Shortcut::command('v').shift());
    let Some(ImageRequest::Flip(flipped, Flip::Vertical)) = h.app.request.take() else {
        panic!()
    };
    assert!(!Arc::ptr_eq(&source, &flipped));
    h.shortcut(Shortcut::command('c'));
    assert!(
        matches!(h.app.request.take(), Some(ImageRequest::Copy(image)) if Arc::ptr_eq(&image, &flipped))
    );
    h.shortcut(Shortcut::command('s'));
    h.app
        .viewer
        .export
        .chosen(FileDialogOutcome::Chosen(&["output.png".into()]));
    assert!(Arc::ptr_eq(
        &h.app.viewer.take_export().unwrap().1,
        &flipped
    ));
}

#[test]
fn first_image_after_loading_exposes_a_complete_toolbar_without_pointer_input() {
    let _locale = i18n::test_locale("en-US");
    let mut app = Viewer::default();
    app.loading(&ImageRequest::Open("new.png".into()));
    let mut h = Harness::with(Setup::new().size(800, 600).motion(false), app);
    h.frame();
    h.app.finish(Ok(ImageResult::Opened(
        file("new.png"),
        PixelFrame::allocate(PixelSize::new(1600, 900).unwrap()).unwrap(),
    )));
    let repaint = h.frame().repaint;
    if h.find(Role::Button, "Zoom out").is_none() {
        assert!(repaint);
        h.get(Role::Button, "Save PNG copy");
        h.frame();
    }
    h.get(Role::Button, "Crop");
    h.get(Role::Button, "Rotate left");
    h.get(Role::Button, "Zoom out");
    assert!(!h.settle().repaint);
}

#[test]
fn save_keeps_the_selected_snapshot_across_navigation_and_allows_retry() {
    let _locale = i18n::test_locale("en-US");
    let mut h = viewer(false);
    let original = Arc::clone(&h.app.photo.as_ref().unwrap().image);
    let (_, dialog) = h.shortcut(Shortcut::command('s')).file_dialog.unwrap();
    assert_eq!(dialog.kind, cpui::FileDialogKind::SaveFile);
    assert_eq!(dialog.file_name.as_deref(), Some("example-copy.png"));
    assert_eq!(dialog.filters[0].extensions, ["png"]);
    assert!(h.frame().file_dialog.is_none());
    h.app.finish(Ok(ImageResult::Opened(
        None,
        PixelFrame::allocate(PixelSize::new(1, 2).unwrap()).unwrap(),
    )));
    h.app
        .export
        .chosen(FileDialogOutcome::Chosen(&["snapshot".into()]));
    assert!(h.app.is_saving());
    let (path, pixels) = h.app.take_export().unwrap();
    assert_eq!(path, std::path::Path::new("snapshot.png"));
    assert!(Arc::ptr_eq(&pixels, &original));
    assert!(h.app.take_export().is_none());
    assert!(h.shortcut(Shortcut::command('s')).file_dialog.is_none());
    h.app
        .finish_export(Err(io::ErrorKind::AlreadyExists.into()));
    h.frame();
    assert!(!h.app.is_saving());
    let (_, dialog) = h.shortcut(Shortcut::command('s')).file_dialog.unwrap();
    assert_eq!(dialog.file_name.as_deref(), Some("Glint-copy.png"));
    h.app
        .export
        .chosen(FileDialogOutcome::Chosen(&["wrong.jpg".into()]));
    assert!(matches!(
        h.app.export,
        Export::Finished(Err(io::ErrorKind::InvalidInput))
    ));
    assert!(h.app.take_export().is_none());
}

#[test]
fn compact_save_menu_and_cancel_leave_the_viewer_unchanged() {
    let _locale = i18n::test_locale("zh-CN");
    let mut h = viewer(false);
    h.resize(360, 260);
    let output = h.click(Role::Button, "另存为 PNG 副本");
    assert_eq!(
        output.file_dialog.unwrap().1.kind,
        cpui::FileDialogKind::SaveFile
    );
    h.app.export.chosen(FileDialogOutcome::Cancelled);
    assert!(!h.app.is_saving());
    assert!(h.app.take_export().is_none());
    h.get(Role::Image, "example.png");
}

#[test]
fn browse_rotate_copy_and_compact_menu_dispatch_once() {
    let _locale = i18n::test_locale("en-US");
    let app = Commands {
        viewer: viewer(false).app,
        request: None,
        clipboard: None,
    };
    let mut h = Harness::with(Setup::new().size(800, 600), app);
    h.settle();
    h.key(Key::Right);
    assert!(
        matches!(h.app.request.take(), Some(ImageRequest::Browse(p, 1)) if p == std::path::Path::new("example.png"))
    );
    h.app
        .viewer
        .loading(&ImageRequest::Browse("example.png".into(), 1));
    h.key(Key::Right);
    assert!(matches!(
        h.app.request.as_ref(),
        Some(ImageRequest::Browse(_, 2))
    ));
    h.app.viewer.loading(&h.app.request.take().unwrap());
    h.click(Role::Button, "Previous image");
    assert!(matches!(
        h.app.request.as_ref(),
        Some(ImageRequest::Browse(_, 1))
    ));
    h.app.viewer.loading(&h.app.request.take().unwrap());
    h.key(Key::Left);
    assert!(matches!(
        h.app.request.take(),
        Some(ImageRequest::Browse(_, 0))
    ));
    h.app.viewer.finish(Ok(ImageResult::Unchanged));
    h.click(Role::Button, "Previous image");
    assert!(matches!(
        h.app.request.take(),
        Some(ImageRequest::Browse(_, -1))
    ));
    h.shortcut(Shortcut::command('1'));
    h.settle();
    let before = h.app.viewer.photo.as_ref().unwrap().zoom.target();
    h.shortcut(Shortcut::new(Key::Left).shift());
    assert!(h.app.request.is_none());
    assert_ne!(h.app.viewer.photo.as_ref().unwrap().zoom.target(), before);
    h.shortcut(Shortcut::command('r'));
    assert!(matches!(
        h.app.request.take(),
        Some(ImageRequest::Rotate(_, QuarterTurn::Right))
    ));
    h.shortcut(Shortcut::command('c'));
    assert!(matches!(h.app.request.take(), Some(ImageRequest::Copy(_))));
    h.resize(360, 260);
    h.click(Role::Button, "More actions");
    h.advance(Duration::from_secs(3));
    h.get(Role::Button, "Paste image");
    h.get(Role::Button, "Flip vertically");
    h.key(Key::Escape);
    h.move_to((180., 160.));
    h.settle();
    h.click(Role::Button, "Rotate left");
    assert!(matches!(
        h.app.request.take(),
        Some(ImageRequest::Rotate(_, QuarterTurn::Left))
    ));
    h.settle();
    assert!(h.app.request.is_none());
}

#[test]
fn paste_from_an_offscreen_clipboard_detaches_folder_and_animates() {
    let _locale = i18n::test_locale("zh-CN");
    let bitmap = Bitmap::from_rgba(1, 1, vec![4, 8, 12, 255]).unwrap();
    let clip = cpui::ClipboardImage::from_bitmap(&bitmap).unwrap();
    let app = Commands {
        viewer: viewer(false).app,
        request: None,
        clipboard: Some(clip.clone()),
    };
    let mut h = Harness::with(Setup::new().size(800, 600).motion(true), app);
    h.shortcut(Shortcut::command('v'));
    assert!(matches!(h.app.request.take(), Some(ImageRequest::Paste(image)) if image == clip));
    h.app.clipboard = None;
    h.app.viewer.finish(Ok(ImageResult::Opened(
        None,
        PixelFrame::allocate(PixelSize::new(1, 1).unwrap()).unwrap(),
    )));
    h.frame();
    assert!(h.app.viewer.opacity < 1.);
    h.settle();
    assert_eq!(h.app.viewer.opacity, 1.);
    h.get(Role::Image, "剪贴板图片");
    assert!(h.find(Role::Button, "下一张").is_none());
    h.key(Key::Right);
    assert!(h.app.request.is_none());
    h.app
        .viewer
        .finish(Ok(ImageResult::CopyReady(clip.clone())));
    assert_eq!(h.frame().clipboard_image, Some(clip));
    assert!(h.frame().clipboard_image.is_none());
}

#[test]
fn zoom_finishes_at_the_exact_target_without_idle_repaints() {
    let _locale = i18n::test_locale("en-US");
    let mut h = viewer(true);
    h.settle();
    for delta in [-48., 48., -240., 240.] {
        h.scroll_at((400., 300.), 0., delta);
        let mut frames = 0;
        while h.output().repaint {
            h.advance(Duration::from_nanos(16_666_667));
            frames += 1;
            assert!(frames < 40);
        }
        let zoom = &h.app.photo.as_ref().unwrap().zoom;
        assert_eq!(zoom.shown(), zoom.target());
        if delta.abs() == 48. {
            assert!(frames <= 13, "subpixel spring tail took {frames} frames");
        }
        println!("wheel {delta} settled in {frames} frames");
    }
}

#[test]
fn zoom_animates_at_the_pointer_and_accumulates_wheel_steps() {
    let _locale = i18n::test_locale("en-US");
    let mut h = viewer(true);
    let canvas = h.get(Role::Image, "example.png").rect();
    let shown = |app: &Viewer| {
        let photo = app.photo.as_ref().unwrap();
        photo
            .zoom
            .shown()
            .layout(photo.image.size(), (canvas.w, canvas.h), 1.)
            .unwrap()
    };
    h.get(Role::Button, "50%");
    assert!(h.scroll_at((200., 200.), 0., -240.).repaint);
    h.advance(Duration::from_millis(50));
    let mid = shown(&h.app);
    assert!(mid.zoom > 0.5 && mid.zoom < 1.);
    assert!((mid.bounds.0 + 400. * mid.zoom - 200.).abs() < 0.01);
    h.scroll_at((200., 200.), 0., -240.);
    assert!(!h.settle().repaint);
    h.get(Role::Button, "200%");
    assert_eq!(shown(&h.app).zoom, 2.);
    h.shortcut(Shortcut::command('0'));
    h.advance(Duration::from_millis(50));
    assert!(shown(&h.app).zoom > 0.5 && shown(&h.app).zoom < 2.);
    h.settle();
    h.get(Role::Button, "50%");
    h.double_click(Role::Image, "example.png");
    h.settle();
    h.get(Role::Button, "100%");
    h.click(Role::Button, "Zoom in");
    h.advance(Duration::from_millis(50));
    let interrupted = shown(&h.app).zoom;
    assert!(interrupted > 1. && interrupted < 1.25);
    h.drag_at((220., 220.), (250., 250.));
    h.settle();
    assert_eq!(shown(&h.app).zoom, interrupted);
}

#[test]
fn viewer_interactions_and_failed_replacement() {
    let _locale = i18n::test_locale("zh-CN");
    let mut h = viewer(false);
    let view = |app: &Viewer| app.photo.as_ref().unwrap().zoom.target();
    h.get(Role::Image, "example.png");
    h.get(Role::Button, "50%");
    h.scroll_at((200., 200.), 0., -240.);
    h.frame();
    h.get(Role::Button, "100%");
    let before = view(&h.app);
    h.drag_at((220., 220.), (250., 250.));
    assert_ne!(view(&h.app), before);
    h.click(Role::Button, "适应窗口");
    assert!(view(&h.app).is_fit());
    h.double_click(Role::Image, "example.png");
    assert!(!view(&h.app).is_fit());
    h.key(Key::F11);
    assert!(h.app.fullscreen);
    h.key(Key::Escape);
    assert!(!h.app.fullscreen);
    h.app.finish(Err(io::ErrorKind::InvalidData.into()));
    h.frame();
    h.get(Role::Image, "example.png");
    h.resize(360, 260);
    h.click(Role::Button, "放大");
    h.shortcut(Shortcut::command('0'));
    assert!(view(&h.app).is_fit());
}

#[test]
fn toolbar_hides_without_resizing_and_wakes_for_keyboard_and_pointer() {
    let _locale = i18n::test_locale("en-US");
    let mut h = viewer(true);
    let canvas = h.get(Role::Image, "example.png").rect();
    h.move_to((100., 100.));
    h.advance(Duration::from_secs(3));
    assert!(h.find(Role::Button, "Zoom in").is_none());
    for command in [
        "Open image",
        "Save PNG copy",
        "Copy image",
        "Image information",
    ] {
        h.get(Role::Button, command);
    }
    assert!(h.find(Role::Button, "Next image").is_none());
    for command in ["Rotate left", "Crop", "Full screen"] {
        assert!(h.find(Role::Button, command).is_none());
    }
    assert_eq!(canvas, h.get(Role::Image, "example.png").rect());
    assert!(!h.output().repaint && h.output().wake.is_none());
    h.shortcut(Shortcut::command('1'));
    h.settle();
    assert!(h.find(Role::Button, "100%").is_none());
    h.advance(Duration::from_secs(3));
    h.move_to((110., 110.));
    h.settle();
    h.hover(Role::Button, "Zoom in");
    h.advance(Duration::from_secs(3));
    h.get(Role::Button, "Zoom in");
    h.get(Role::Button, "Crop");
    h.move_to((120., 120.));
    h.advance(Duration::from_secs(3));
    assert!(h.find(Role::Button, "Zoom in").is_none());
    h.key(Key::Tab);
    h.settle();
    h.get(Role::Button, "Zoom in");
    h.advance(Duration::from_secs(3));
    assert!(h.find(Role::Button, "Zoom in").is_none());
}

#[test]
fn arrows_stay_on_opposite_canvas_edges_and_allow_repeated_clicks_after_idle() {
    let _locale = i18n::test_locale("en-US");
    for (width, height, fullscreen) in [(960, 680, false), (360, 260, false), (960, 680, true)] {
        let app = Commands {
            viewer: viewer(true).app,
            request: None,
            clipboard: None,
        };
        let mut h = Harness::with(Setup::new().size(width, height).motion(true), app);
        if fullscreen {
            h.key(Key::F11);
        }
        h.settle();
        let canvas = h.get(Role::Image, "example.png").rect();
        let left = h.get(Role::Button, "Previous image").rect();
        let right = h.get(Role::Button, "Next image").rect();
        assert!(left.x < canvas.x + 30. && right.x + right.w > canvas.x + canvas.w - 30.);
        for button in [left, right] {
            assert!((button.y + button.h * 0.5 - canvas.y - canvas.h * 0.5).abs() < 1.);
        }
        h.hover(Role::Button, "Next image");
        h.advance(Duration::from_secs(3));
        h.settle();
        assert!(h.find(Role::Button, "Zoom in").is_none());
        for steps in [1, 2] {
            h.click(Role::Button, "Next image");
            let request = h.app.request.take().unwrap();
            assert!(matches!(request, ImageRequest::Browse(_,n) if n==steps));
            h.app.viewer.loading(&request);
            h.advance(Duration::from_secs(3));
            assert_eq!(h.get(Role::Button, "Next image").rect(), right);
        }
        h.move_to((150., 140.));
        h.advance(Duration::from_secs(3));
        h.settle();
        assert!(h.find(Role::Button, "Next image").is_none());
    }
}

#[test]
fn floating_controls_use_the_window_palette_and_clear_completely_on_idle() {
    let _locale = i18n::test_locale("en-US");
    for theme in [cpui::Theme::light(), cpui::Theme::dark()] {
        check_floating_controls(theme);
    }
}

fn check_floating_controls(theme: cpui::Theme) {
    let mut image = PixelFrame::allocate(PixelSize::new(800, 560).unwrap()).unwrap();
    for row in image.pixels_mut().as_chunks_mut::<{ 800 * 4 }>().0 {
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let level = match x {
                0..100 => 0,
                700.. => 255,
                _ if x % 2 == 0 => 255,
                _ => 0,
            };
            *pixel = [level, level, level, 255];
        }
    }
    image.refresh_opacity();
    let mut viewer = Viewer::default();
    viewer.finish(Ok(ImageResult::Opened(file("contrast.png"), image)));
    let mut h = Harness::with(
        Setup::new().size(800, 600).theme(theme).motion(false),
        viewer,
    );
    h.settle();
    let bar = h.app.toolbar.bounds.unwrap();
    let [left, right] = h.app.toolbar.arrows.unwrap();
    let active = h.snapshot();
    let channel = |rect: Rect, offset: usize| {
        let x = rect.x as usize + offset;
        let y = (rect.y + rect.h * 0.5) as usize;
        (active.pixels[y * 800 + x] >> 8) & 255
    };
    // The same window color should dominate on both dark and bright pixels.
    let window = (active.pixels[3 * 800 + 3] >> 8) & 255;
    let dark = channel(left, 7);
    let light = channel(right, 7);
    assert!(dark.abs_diff(window) < 24 && light.abs_diff(window) < 24);
    assert!((8..24).contains(&light.abs_diff(dark)));
    for offset in [9, 10] {
        assert!(channel(bar, offset).abs_diff(window) < 24);
    }
    assert!((8..24).contains(&channel(bar, 9).abs_diff(channel(bar, 10))));
    let y = (bar.y + bar.h * 0.5) as usize;
    assert_eq!(active.pixels[y * 800 + 160] & 0xffffff, 0xffffff);
    assert_eq!(active.pixels[y * 800 + 161] & 0xffffff, 0);
    h.advance(Duration::from_secs(3));
    h.settle();
    assert!(h.app.toolbar.bounds.is_none() && h.app.toolbar.arrows.is_none());
    let idle = h.snapshot();
    for x in 0..800 {
        let expected = match x {
            0..100 => 0,
            700.. => 0xffffff,
            _ if x % 2 == 0 => 0xffffff,
            _ => 0,
        };
        assert_eq!(idle.pixels[y * 800 + x] & 0xffffff, expected);
    }
}

#[test]
fn fullscreen_and_transparency_at_minimum_size() {
    let _locale = i18n::test_locale("zh-CN");
    let mut h = viewer(false);
    h.resize(360, 260);
    h.settle();
    let bar = h.app.toolbar.bounds.unwrap();
    assert!(bar.x >= 0. && bar.x + bar.w <= 360.);
    let canvas = h.get(Role::Image, "example.png").rect();
    let pixels = &h.snapshot().pixels;
    let i = (canvas.y as usize + 40) * 360 + 100;
    assert_ne!(pixels[i], pixels[i + 10]);
    assert_eq!(pixels[i], pixels[i + 20]);
    h.get(Role::Button, "最小化");
    h.get(Role::Button, "最大化");
    h.get(Role::Button, "关闭查看器");
    h.click(Role::Button, "全屏");
    h.settle();
    assert!(h.find(Role::Button, "关闭查看器").is_none());
    let bar = h.app.toolbar.bounds.unwrap();
    assert!(bar.x >= 0. && bar.x + bar.w <= 360.);
    assert_eq!(h.get(Role::Image, "example.png").rect().h, 260.);
    h.move_to((30., 40.));
    h.advance(Duration::from_secs(3));
    assert!(h.find(Role::Button, "退出全屏").is_none());
    h.key(Key::Escape);
    assert!(!h.app.fullscreen);
    h.settle();
    h.get(Role::Button, "关闭查看器");
}

/// Run with `cargo test --release --workspace --lib zoom_cost -- --ignored --nocapture`.
#[test]
#[ignore = "offscreen timing probe with up to 127 MiB of source pixels"]
fn zoom_cost() {
    use std::time::Instant;

    let _locale = i18n::test_locale("en-US");
    for (width, height) in [(3840, 2160), (7680, 4320)] {
        let mut image = PixelFrame::allocate(PixelSize::new(width, height).unwrap()).unwrap();
        let (pixels, _) = image.pixels_mut().as_chunks_mut::<4>();
        for (index, pixel) in pixels.iter_mut().enumerate() {
            let x = index % width as usize;
            let y = index / width as usize;
            pixel.copy_from_slice(&[x as u8, y as u8, (x ^ y) as u8, 255]);
        }
        let scan = Instant::now();
        image.refresh_opacity();
        println!("{width}x{height} opacity scan {:?}", scan.elapsed());
        let mut app = Viewer::default();
        app.finish(Ok(ImageResult::Opened(file("pattern.png"), image)));
        let mut h = Harness::with(Setup::new().size(1920, 1080).motion(true), app);
        h.settle();
        let mut samples = Vec::with_capacity(96);
        for cycle in 0..9 {
            let delta = if cycle % 2 == 0 { -240. } else { 240. };
            h.scroll_at((700., 440.), 0., delta);
            for _ in 0..12 {
                let start = Instant::now();
                h.advance(Duration::from_nanos(16_666_667));
                if cycle != 0 {
                    samples.push(start.elapsed());
                }
            }
            h.settle();
        }
        samples.sort_unstable();
        println!(
            "{width}x{height}, {} zoom frames, median {:?}, p95 {:?}",
            samples.len(),
            samples[samples.len() / 2],
            samples[samples.len() * 95 / 100]
        );
        h.shortcut(Shortcut::command('1'));
        h.settle();
        h.press_at((700., 440.));
        samples.clear();
        for step in 0..96 {
            let x = 700. + (step % 24) as f32 * 6.;
            let start = Instant::now();
            h.move_to((x, 440.));
            samples.push(start.elapsed());
        }
        h.release_at((700., 440.));
        samples.sort_unstable();
        println!(
            "{width}x{height}, 96 pan frames at 100%, median {:?}, p95 {:?}",
            samples[samples.len() / 2],
            samples[samples.len() * 95 / 100]
        );
    }
}

#[test]
fn grayscale_at_native_size_waits_for_rgba_and_keeps_the_original() {
    let _locale = i18n::test_locale("en-US");
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../glint-media/tests/fixtures/orientation-1.jpg");
    let (image, format) = glint_media::decode_with_format(&path).unwrap();
    let mut viewer = Viewer::default();
    viewer.finish(Ok(ImageResult::Opened(
        Some(ImageFile {
            path,
            format,
            bytes: None,
        }),
        image,
    )));
    let mut h = Harness::with(Setup::new().size(800, 600).motion(false), viewer);
    h.settle();
    let job = h.app.take_resize().unwrap();
    assert_eq!(job.size, job.source.size());
    assert_eq!(job.source.pixel_format(), "Gray8");
    let raster = job.source.display(job.size, &|| false).unwrap();
    let gray = u32::from(raster.pixels()[0]) * 0x010101;
    h.app.finish_resize(&job, raster);
    h.settle();
    assert!(
        h.snapshot()
            .pixels
            .iter()
            .filter(|p| **p & 0xffffff == gray)
            .count()
            >= 64
    );
    assert!(h.app.take_resize().is_none());
    assert_eq!(h.app.photo.as_ref().unwrap().image.pixels().len(), 32 * 16);
}

#[test]
fn zoomed_rgb_pans_request_only_visible_pixels_and_reject_a_late_region() {
    use std::io::Write;
    let _locale = i18n::test_locale("en-US");
    // A 2400 x 400 QOI with a red left half and a blue right half.
    let path = std::env::temp_dir().join(format!("glint-pan-{}.qoi", std::process::id()));
    let mut bytes = b"qoif".to_vec();
    bytes.extend(2400u32.to_be_bytes());
    bytes.extend(400u32.to_be_bytes());
    bytes.extend([3, 0]);
    for _ in 0..400 {
        for color in [[255, 0, 0], [0, 0, 255]] {
            bytes.push(0xfe);
            bytes.extend(color);
            // 1 explicit sample, 19 runs of 62 and a run of 21.
            bytes.extend([0xfd; 19]);
            bytes.push(0xd4);
        }
    }
    bytes.extend([0, 0, 0, 0, 0, 0, 0, 1]);
    std::fs::File::create_new(&path)
        .unwrap()
        .write_all(&bytes)
        .unwrap();
    let (image, _) = glint_media::decode_with_format(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let mut viewer = Viewer::default();
    viewer.finish(Ok(ImageResult::Opened(None, image)));
    let mut h = Harness::with(Setup::new().size(800, 600).motion(false), viewer);
    let render = |job: &Resize| {
        job.source
            .display_region(job.size, job.region, &|| false)
            .unwrap()
    };
    h.settle();
    let fit = h.app.take_resize().unwrap();
    h.app.finish_resize(&fit, render(&fit));
    h.settle();
    h.click(Role::Button, "33%");
    h.settle();
    let centered = h.app.take_resize().unwrap();
    assert_eq!(centered.size, centered.source.size());
    assert_eq!(centered.region.size, PixelSize::new(1200, 400).unwrap());
    h.drag_at((650., 300.), (300., 300.));
    h.settle();
    let right = h.app.take_resize().unwrap();
    assert!(right.region.x > centered.region.x);
    assert_eq!(right.region.size, centered.region.size);
    h.app.finish_resize(&right, render(&right));
    // Paint different colors into the late completion to expose a stale placement.
    let mut late = render(&centered);
    late.pixels_mut().fill(255);
    h.app.finish_resize(&centered, late);
    h.settle();
    let snapshot = h.snapshot();
    assert_eq!(snapshot.pixels[300 * 800 + 20] & 0xffffff, 0xff0000);
    assert_eq!(snapshot.pixels[300 * 800 + 100] & 0xffffff, 0x0000ff);
    h.drag_at((300., 300.), (310., 300.));
    h.settle();
    assert!(h.app.take_resize().is_none());
    h.shortcut(Shortcut::command('0'));
    h.settle();
    assert!(h.app.take_resize().is_none());
}

#[test]
fn native_rgba_uses_the_installed_view_and_retries_after_cancelled_navigation() {
    let _locale = i18n::test_locale("en-US");
    let size = PixelSize::new(600, 440).unwrap();
    let mut viewer = Viewer::default();
    viewer.set_native_view_required(true);
    viewer.finish(Ok(ImageResult::Opened(
        file("example.png"),
        PixelFrame::allocate(size).unwrap(),
    )));
    let mut h = Harness::with(Setup::new().size(600, 480).motion(false), viewer);
    h.settle();
    let before = h.app.take_resize().unwrap();
    assert_eq!(before.region.size, size);
    let mut view = PixelFrame::allocate(size).unwrap();
    view.pixels_mut()
        .as_chunks_mut::<4>()
        .0
        .fill([12, 56, 78, 255]);
    h.app
        .loading(&ImageRequest::Browse("example.png".into(), 1));
    assert!(!h.app.resize_is_current(&before, &view));
    h.app.finish(Err(io::ErrorKind::Interrupted.into()));
    h.settle();
    let retry = h.app.take_resize().unwrap();
    assert!(Arc::ptr_eq(&before.source, &retry.source));
    assert!(h.app.finish_resize(&retry, view));
    h.settle();
    // Different display pixels make a direct source-paint bypass observable.
    assert_eq!(h.snapshot().pixels[240 * 600 + 300] & 0xffffff, 0x0c384e);
    assert_eq!(&retry.source.pixels()[..4], &[0; 4]);
    assert!(h.app.take_resize().is_none());
}

#[test]
fn filtered_pixels_follow_dpi_ignore_late_frames_and_never_replace_the_source() {
    let _locale = i18n::test_locale("en-US");
    let mut h = Harness::with(
        Setup::new()
            .size(800, 600)
            .scale(1.5)
            .theme(cpui::Theme::dark()),
        viewer(false).app,
    );
    h.settle();
    let job = h.app.take_resize().unwrap();
    assert_eq!(job.size, PixelSize::new(1200, 675).unwrap());
    assert!(h.app.take_resize().is_none());
    let mut raster = PixelFrame::allocate(job.size).unwrap();
    raster
        .pixels_mut()
        .as_chunks_mut::<4>()
        .0
        .fill([255, 0, 0, 255]);
    h.app.finish_resize(&job, raster);
    h.settle();
    let snap = h.snapshot();
    assert_eq!(
        snap.pixels[snap.pixels.len() / 2 + 600] & 0xffffff,
        0xff0000
    );
    assert!(Arc::ptr_eq(
        &job.source,
        &h.app.photo.as_ref().unwrap().image
    ));
    h.resize(640, 480);
    h.settle();
    let smaller = h.app.take_resize().unwrap();
    assert_eq!(smaller.size, PixelSize::new(960, 540).unwrap());
    let late = PixelFrame::allocate(job.size).unwrap();
    assert!(!h.app.resize_is_current(&job, &late));
    h.app
        .finish_resize(&job, PixelFrame::allocate(job.size).unwrap());
    // The late frame has the same size as the cached red frame, but is transparent.
    let photo = h.app.photo.as_ref().unwrap();
    let cached = photo.raster.pixels.as_ref().unwrap();
    assert_eq!(cached.size(), job.size);
    assert_eq!(&cached.pixels()[..4], &[255, 0, 0, 255]);
    h.app.finish(Ok(ImageResult::Flipped(
        job.source.flipped(Flip::Horizontal).unwrap(),
    )));
    h.settle();
    h.app
        .finish_resize(&smaller, PixelFrame::allocate(smaller.size).unwrap());
    assert!(h.app.photo.as_ref().unwrap().raster.pixels.is_none());
    assert!(h.app.take_resize().is_some());
}

#[test]
fn provisional_jpeg_preserves_navigation_origin_and_rolls_back_on_failure() {
    let _locale = i18n::test_locale("en-US");
    let mut h = viewer(false);
    let original = Arc::clone(&h.app.photo.as_ref().unwrap().image);
    h.app
        .loading(&ImageRequest::Browse("example.png".into(), 1));
    h.app.preview(
        "next.jpg".into(),
        PixelSize::new(8640, 5760).unwrap(),
        PixelFrame::allocate(PixelSize::new(800, 533).unwrap()).unwrap(),
    );
    h.settle();
    h.get(Role::Image, "next.jpg");
    h.get(Role::Button, "9%");
    assert!(h.shortcut(Shortcut::command('s')).file_dialog.is_none());
    assert!(h.app.take_resize().is_none());
    h.app.finish(Err(io::ErrorKind::InvalidData.into()));
    h.settle();
    h.get(Role::Image, "example.png");
    assert!(Arc::ptr_eq(&original, &h.app.photo.as_ref().unwrap().image));
}
