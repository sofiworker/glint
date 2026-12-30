use super::*;
use cpui_test::{Harness, Role, Setup};

struct Canvas {
    desktop: DesktopRect,
    pixels: PixelFrame,
    selection: Selection,
}

impl cpui::App for Canvas {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.selection.show(ui, 1, self.desktop);
    }

    fn paint(&mut self, _: u32, frame: &mut Frame<'_>, rect: Rect) {
        self.selection
            .paint(frame, rect, self.desktop, &self.pixels);
    }
}

fn canvas(scale: f32) -> Harness<Canvas> {
    scene(scale, 400, cpui::Theme::light())
}

fn scene(scale: f32, logical_width: u32, theme: cpui::Theme) -> Harness<Canvas> {
    let width = (logical_width as f32 * scale) as u32;
    let height = (240. * scale) as u32;
    let desktop = DesktopRect::new(-(width as i32), -40, width, height).unwrap();
    let pixels = PixelFrame::from_pixels(
        desktop.size(),
        [192, 96, 48, 255].repeat((width * height) as usize),
    )
    .unwrap();
    let app = Canvas {
        desktop,
        pixels,
        selection: Selection::new(
            vec![DesktopRect::new(0, -40, width, height).unwrap(), desktop],
            vec![],
        )
        .unwrap(),
    };
    Harness::with(
        Setup::new()
            .size(logical_width, 240)
            .scale(scale)
            .theme(theme),
        app,
    )
}

#[test]
fn reverse_drag_returns_source_pixels_at_fractional_dpi() {
    let _locale = crate::i18n::test_locale("en-US");
    for (scale, side, x, y) in [
        (1., 48, -280, 40),
        (1.25, 60, -350, 60),
        (1.5, 72, -420, 80),
    ] {
        let mut h = canvas(scale);
        h.get(Role::Image, "Select screenshot area");
        h.drag_at((168., 128.), (120., 80.));
        h.settle();
        h.get(Role::Label, &format!("{side} × {side} px"));
        let snapshot = h.snapshot();
        let sample = |x: f32| {
            snapshot.pixels[(94. * scale) as usize * snapshot.width as usize + (x * scale) as usize]
                & 0xffffff
        };
        assert_eq!(sample(132.), 0xc06030);
        assert!(sample(72.) < 0xc06030);
        assert_eq!(sample(120.), 0xffffff);
        h.key(Key::Enter);
        assert_eq!(
            h.app.selection.decision(),
            Some(Decision::Edit(DesktopRect::new(x, y, side, side).unwrap()))
        );
    }
}

#[test]
fn captured_pointer_can_leave_the_window_without_drawing_a_false_edge() {
    let _locale = crate::i18n::test_locale("en-US");
    let mut h = canvas(1.25);
    h.drag_at((360., 60.), (440., 140.));
    h.settle();
    h.get(Role::Label, "100 × 100 px");
    assert_eq!(h.snapshot().pixels[100 * 500 + 499] & 0xffffff, 0xc06030);
    h.key(Key::Enter);
    assert_eq!(
        h.app.selection.decision(),
        Some(Decision::Edit(DesktopRect::new(-50, 35, 100, 100).unwrap()))
    );
}

#[test]
fn empty_drag_does_not_confirm_and_escape_always_cancels() {
    let _locale = crate::i18n::test_locale("zh-CN");
    let mut h = canvas(1.);
    h.get(Role::Image, "选择截图区域");
    h.key(Key::Enter);
    assert_eq!(h.app.selection.decision(), None);
    h.drag_at((80., 80.), (80., 120.));
    h.key(Key::Enter);
    assert_eq!(h.app.selection.decision(), None);
    h.press_at((40., 100.));
    h.move_to((80., 120.));
    h.key(Key::Escape);
    assert_eq!(h.app.selection.decision(), Some(Decision::Cancel));
}

#[test]
fn window_hover_is_only_a_preview_and_click_uses_the_frontmost_visible_frame() {
    let _locale = crate::i18n::test_locale("en-US");
    let mut h = canvas(1.);
    let desktop = h.app.desktop;
    let front = DesktopRect::new(-420, -60, 160, 140).unwrap();
    let rear = DesktopRect::new(-350, 0, 200, 140).unwrap();
    let hidden = DesktopRect::new(0, 0, 100, 100).unwrap();
    h.app.selection = Selection::new(vec![desktop], vec![hidden, front, rear]).unwrap();
    h.move_to((180., 90.));
    h.settle();
    assert_eq!(h.app.selection.shown(), Some(rear));
    h.move_to((90., 90.));
    h.settle();
    h.get(Role::Label, "Click to select window · Drag for a region");
    let clipped = DesktopRect::new(-400, -40, 140, 120).unwrap();
    assert_eq!(h.app.selection.shown(), Some(clipped));
    assert_eq!(h.app.selection.windows.len(), 2);
    h.key(Key::Enter);
    assert_eq!(h.app.selection.decision(), None);
    h.click_at((90., 90.));
    h.settle();
    assert_eq!(h.app.selection.area, Some(clipped));
    h.move_to((180., 90.));
    assert_eq!(h.app.selection.shown(), Some(clipped));
    h.click(Role::Button, "Reselect");
    h.settle();
    assert_eq!(h.app.selection.area, None);
    h.drag_at((90., 90.), (150., 120.));
    h.settle();
    let custom = DesktopRect::new(-310, 50, 60, 30).unwrap();
    assert_eq!(h.app.selection.area, Some(custom));
    let edit = h.get(Role::Button, "Edit").center();
    h.click_at(edit);
    assert_eq!(h.app.selection.decision(), Some(Decision::Edit(custom)));
}

#[test]
fn double_click_accepts_a_selected_window_and_right_click_cancels_a_drag() {
    let _locale = crate::i18n::test_locale("en-US");
    let mut h = canvas(1.);
    let window = DesktopRect::new(-360, 0, 180, 110).unwrap();
    h.app.selection.windows = vec![window];
    h.click_at((120., 90.));
    assert_eq!(h.app.selection.decision(), None);
    h.click_at((120., 90.));
    assert_eq!(h.app.selection.decision(), Some(Decision::Edit(window)));

    let mut h = canvas(1.);
    h.press_at((100., 100.));
    h.move_to((120., 120.));
    h.secondary_click_at((120., 120.));
    assert_eq!(h.app.selection.decision(), Some(Decision::Cancel));
}

#[test]
fn moving_and_resizing_preserve_the_opposite_edges_and_single_pixel_steps() {
    let _locale = crate::i18n::test_locale("en-US");
    let mut h = canvas(1.5);
    h.drag_at((80., 60.), (200., 140.));
    h.settle();
    h.drag_at((120., 100.), (148., 112.));
    h.settle();
    assert_eq!(h.app.selection.area, DesktopRect::new(-438, 68, 180, 120));
    h.drag_at((108., 72.), (100., 52.));
    h.settle();
    assert_eq!(h.app.selection.area, DesktopRect::new(-450, 38, 192, 150));
    h.drag_at((228., 100.), (240., 80.));
    h.settle();
    assert_eq!(h.app.selection.area, DesktopRect::new(-450, 38, 210, 150));
    h.key(Key::Right);
    h.key(Key::Up);
    h.hold_shift(true);
    h.key(Key::Right);
    h.key(Key::Down);
    h.hold_shift(false);
    h.settle();
    assert_eq!(h.app.selection.area, DesktopRect::new(-449, 37, 211, 151));
    h.get(Role::Label, "211 × 151 px");
    h.click(Role::Button, "Cancel screenshot");
    assert_eq!(h.app.selection.decision(), Some(Decision::Cancel));
}

#[test]
fn resize_targets_on_all_eight_sides_clamp_to_one_physical_pixel() {
    let bounds = DesktopRect::new(-200, -100, 400, 200).unwrap();
    let area = DesktopRect::new(-50, -50, 100, 100).unwrap();
    for x in [-50, 0, 50] {
        for y in [-50, 0, 50] {
            let mode = Mode::hit(Some(area), (x, y), 1.5);
            let delta = (i64::from(-x * 10), i64::from(-y * 10));
            let rect = drag::adjust(area, mode, delta, bounds).unwrap();
            let limits = |v| match v {
                -50 => (49, 50),
                0 => (-50, 50),
                _ => (-50, -49),
            };
            assert_eq!((rect.origin().0, rect.end().0), limits(x));
            assert_eq!((rect.origin().1, rect.end().1), limits(y));
        }
    }
    assert_eq!(
        drag::adjust(area, Mode::Move, (-1000, 1000), bounds),
        DesktopRect::new(-200, 0, 100, 100)
    );
    let tiny = DesktopRect::new(-2, -2, 1, 1).unwrap();
    assert!(Mode::hit(Some(tiny), (-2, -2), 2.) == Mode::Move);
    assert!(Mode::hit(Some(tiny), (20, 20), 2.) == Mode::Draw);
}

#[test]
fn a_gap_cannot_swallow_the_selection_and_only_one_display_owns_the_toolbar() {
    let _locale = crate::i18n::test_locale("en-US");
    let mut h = canvas(1.);
    let left = h.app.desktop;
    let right = DesktopRect::new(0, 80, 600, 360).unwrap();
    assert!(Selection::new(vec![], vec![]).is_none());
    h.app.selection = Selection::new(vec![left, right], vec![]).unwrap();
    h.drag_at((240., 40.), (320., 88.));
    h.settle();
    let original = h.app.selection.area;
    h.drag_at((280., 64.), (480., 64.));
    h.settle();
    assert_eq!(h.app.selection.area, original);
    h.drag_at((320., 88.), (560., 240.));
    h.settle();
    let bar = |d, scale| h.app.selection.toolbar(d, scale, (400., 240.));
    assert!(bar(left, 1.).is_some());
    assert!(bar(right, 1.5).is_none());
    h.app.selection.area = DesktopRect::new(-8, 80, 350, 360);
    let selection = &h.app.selection;
    assert!(selection.toolbar(left, 1., (400., 240.)).is_none());
    let bar = selection.toolbar(right, 1.5, (400., 240.)).unwrap().bounds;
    assert!(bar.x >= 0. && bar.right() <= 400. && bar.y >= 0. && bar.bottom() <= 240.);
}

#[test]
fn toolbar_clicks_do_not_move_a_fullscreen_selection() {
    let _locale = crate::i18n::test_locale("zh-CN");
    let mut h = canvas(1.25);
    let area = h.app.desktop;
    h.app.selection.windows = vec![area];
    h.click_at((100., 100.));
    h.settle();
    h.get(Role::Button, "取消截图");
    let reset = h.get(Role::Button, "重新框选").center();
    h.click_at(reset);
    h.settle();
    assert_eq!(h.app.selection.area, None);
    assert_eq!(h.app.selection.decision(), None);
    h.click_at((100., 100.));
    h.settle();
    let edit = h.get(Role::Button, "编辑").center();
    h.click_at(edit);
    assert_eq!(h.app.selection.decision(), Some(Decision::Edit(area)));
}

#[test]
fn returning_to_the_press_point_does_not_convert_a_drag_into_a_window_click() {
    let _locale = crate::i18n::test_locale("en-US");
    let mut h = canvas(1.);
    h.app.selection.windows = vec![h.app.desktop];
    h.press_at((60., 80.));
    h.move_to((130., 140.));
    h.release_at((60., 80.));
    h.settle();
    h.key(Key::Enter);
    assert_eq!(h.app.selection.area, None);
    assert_eq!(h.app.selection.decision(), None);
}

#[test]
fn narrow_dark_toolbar_fits_and_enter_activates_the_focused_action() {
    let _locale = crate::i18n::test_locale("en-US");
    let mut h = scene(1.5, 220, cpui::Theme::dark());
    h.drag_at((80., 160.), (180., 224.));
    h.settle();
    for name in ["Reselect", "Cancel screenshot", "Record region", "Edit"] {
        let bounds = h.get(Role::Button, name).rect();
        assert!(bounds.x >= 0. && bounds.right() <= 220. && bounds.bottom() < 160.);
    }
    h.key(Key::Tab);
    assert_eq!(h.focused().unwrap().name(), Some("Reselect"));
    h.key(Key::Enter);
    h.settle();
    assert_eq!(h.app.selection.area, None);
    assert_eq!(h.app.selection.decision(), None);
}

fn selected_canvas() -> Harness<Canvas> {
    let mut h = canvas(1.);
    h.drag_at((50., 20.), (340., 130.));
    h.settle();
    h
}

#[test]
fn markup_takes_pointer_capture_and_does_not_move_or_publish_a_partial_selection() {
    let _locale = crate::i18n::test_locale("en-US");
    let mut h = selected_canvas();
    let area = h.app.selection.area.unwrap();
    h.click(Role::Button, "Rectangle");
    h.press_at((70., 50.));
    h.move_to((160., 80.));
    h.settle();
    assert!(h.find(Role::Button, "Edit").is_none());
    h.key(Key::Enter);
    h.shortcut(cpui::Shortcut::command('c'));
    assert_eq!(h.app.selection.decision(), None);
    assert!(h.app.selection.annotations().is_empty());
    h.release_at((360., 160.));
    h.settle();
    let [Annotation::Rectangle(rect, ink)] = h.app.selection.annotations() else {
        panic!("expected one clipped rectangle");
    };
    assert_eq!(*rect, DesktopRect::new(-330, 10, 270, 80).unwrap());
    assert_eq!(*ink, markup::COLORS[0]);
    h.click(Role::Button, "Change ink color");
    h.click(Role::Button, "Arrow");
    h.drag_at((72., 55.), (148., 105.));
    h.settle();
    assert!(matches!(h.app.selection.annotations().last(),
        Some(Annotation::Arrow((-328, 15), (-252, 65), ink)) if *ink == markup::COLORS[1]));
    h.click(Role::Button, "Pen");
    h.press_at((160., 70.));
    h.move_to((180., 90.));
    h.release_at((200., 80.));
    h.settle();
    assert!(
        matches!(h.app.selection.annotations().last(), Some(Annotation::Pen(points, _))
        if points.as_ref() == [(-240, 30), (-220, 50), (-200, 40)])
    );
    h.click(Role::Button, "Pen");
    h.drag_at((100., 60.), (120., 80.));
    h.key(Key::Down);
    h.click(Role::Button, "Reselect");
    assert_eq!(h.app.selection.area, Some(area));
    assert_eq!(h.app.selection.annotations().len(), 3);
    h.key(Key::Enter);
    assert_eq!(h.app.selection.decision(), Some(Decision::Edit(area)));
}

#[test]
fn mosaic_undo_redo_and_new_ink_use_physical_pixels_at_fractional_dpi() {
    let _locale = crate::i18n::test_locale("en-US");
    let mut h = scene(1.5, 800, cpui::Theme::dark());
    h.drag_at((60., 20.), (660., 150.));
    h.settle();
    h.click(Role::Button, "Mosaic");
    h.drag_at((168., 94.), (120., 40.));
    h.settle();
    let pixel = |h: &Harness<Canvas>, x: usize, y: usize| {
        let snap = h.snapshot();
        snap.pixels[y * snap.width as usize + x] & 0xffffff
    };
    assert_eq!(pixel(&h, 180, 60), 0x404a5a);
    assert_ne!(pixel(&h, 252, 141), 0xc06030);
    assert_eq!(pixel(&h, 253, 141), 0xc06030);
    assert_eq!(pixel(&h, 252, 142), 0xc06030);
    h.shortcut(cpui::Shortcut::command('z'));
    h.settle();
    assert_eq!(pixel(&h, 180, 60), 0xc06030);
    h.shortcut(cpui::Shortcut::command('z').shift());
    h.settle();
    assert_eq!(pixel(&h, 180, 60), 0x404a5a);
    h.click(Role::Button, "Undo (Ctrl+Z)");
    h.click(Role::Button, "Redo (Ctrl+Y)");
    assert_eq!(h.app.selection.annotations().len(), 1);
    h.shortcut(cpui::Shortcut::command('z'));
    h.click(Role::Button, "Pen");
    h.click_at((220., 95.));
    h.shortcut(cpui::Shortcut::command('y'));
    assert!(matches!(
        h.app.selection.annotations(),
        [Annotation::Pen(..)]
    ));
    h.shortcut(cpui::Shortcut::command('z'));
    h.click(Role::Button, "Pen");
    h.key(Key::Right);
    h.shortcut(cpui::Shortcut::command('y'));
    assert!(h.app.selection.annotations().is_empty());
}

#[test]
fn text_drafts_own_enter_and_escape_and_never_become_a_save_or_copy() {
    let _locale = crate::i18n::test_locale("en-US");
    let mut h = selected_canvas();
    h.click(Role::Button, "Text");
    h.click_at((125., 95.));
    h.settle();
    h.type_text("discard");
    h.key(Key::Escape);
    h.settle();
    assert!(h.app.selection.annotations().is_empty());
    assert!(!h.app.selection.markup.typing());
    assert_eq!(h.app.selection.decision(), None);
    h.click_at((140., 90.));
    h.settle();
    h.type_text("Glint");
    assert!(
        h.shortcut(cpui::Shortcut::command('s'))
            .file_dialog
            .is_none()
    );
    h.key(Key::Enter);
    h.settle();
    assert_eq!(h.app.selection.decision(), None);
    assert!(matches!(h.app.selection.annotations(),
        [Annotation::Label((-260, 50), text, _)] if text.as_ref() == "Glint"));
    h.shortcut(cpui::Shortcut::command('z'));
    assert!(h.app.selection.annotations().is_empty());
    h.shortcut(cpui::Shortcut::command('y'));
    assert_eq!(h.app.selection.annotations().len(), 1);
    h.click(Role::Button, "Copy screenshot");
    assert_eq!(
        h.app.selection.decision(),
        h.app.selection.area.map(Decision::Copy)
    );
}

#[test]
fn cancelled_saves_and_failed_copies_keep_redactions_and_unlock_retry() {
    let _locale = crate::i18n::test_locale("en-US");
    let mut h = selected_canvas();
    let area = h.app.selection.area.unwrap();
    h.click(Role::Button, "Mosaic");
    h.drag_at((120., 42.), (160., 90.));
    h.settle();
    let (id, dialog) = h
        .click(Role::Button, "Save screenshot as PNG")
        .file_dialog
        .unwrap();
    assert_eq!(dialog.kind, cpui::FileDialogKind::SaveFile);
    assert_eq!(dialog.filters[0].extensions, ["png"]);
    assert!(
        h.shortcut(cpui::Shortcut::command('s'))
            .file_dialog
            .is_none()
    );
    h.ctx.input.file_dialog = Some((id, vec![]));
    h.frame();
    h.settle();
    assert_eq!(h.app.selection.decision(), None);
    for path in ["wrong.jpg", "copy"] {
        let (id, _) = h
            .shortcut(cpui::Shortcut::command('s'))
            .file_dialog
            .unwrap();
        h.ctx.input.file_dialog = Some((id, vec![path.into()]));
        h.frame();
        h.settle();
        if path == "wrong.jpg" {
            assert_eq!(h.app.selection.decision(), None);
        }
    }
    assert_eq!(
        h.app.selection.decision(),
        Some(Decision::Save(area, "copy.png".into()))
    );
    h.app.selection.retry(io::ErrorKind::AlreadyExists);
    h.frame();
    h.settle();
    assert!(matches!(
        h.app.selection.annotations(),
        [Annotation::Mosaic(_)]
    ));
    assert!(
        h.shortcut(cpui::Shortcut::command('c'))
            .clipboard_image
            .is_none()
    );
    assert_eq!(h.app.selection.decision(), Some(Decision::Copy(area)));
    h.frame();
    h.get(Role::Label, "Copying screenshot…");
    assert!(
        h.shortcut(cpui::Shortcut::command('s'))
            .file_dialog
            .is_none()
    );
    h.key(Key::Escape);
    assert_eq!(h.app.selection.decision(), Some(Decision::Copy(area)));
    h.app.selection.retry(io::ErrorKind::ResourceBusy);
    h.frame();
    assert_eq!(h.app.selection.decision(), None);
    h.get(
        Role::Label,
        "Clipboard busy. Try copying again or save a PNG.",
    );
    assert_eq!(h.app.selection.area, Some(area));
    assert!(matches!(
        h.app.selection.annotations(),
        [Annotation::Mosaic(_)]
    ));
    h.click(Role::Button, "Copy screenshot");
    assert_eq!(h.app.selection.decision(), Some(Decision::Copy(area)));
    h.app.selection.retry(io::ErrorKind::Other);
    h.frame();
    assert!(
        h.shortcut(cpui::Shortcut::command('s'))
            .file_dialog
            .is_some()
    );
    assert!(matches!(
        h.app.selection.annotations(),
        [Annotation::Mosaic(_)]
    ));
}

#[test]
fn full_screen_toolbar_moves_away_and_a_mask_includes_both_pointer_pixels() {
    let _locale = crate::i18n::test_locale("zh-CN");
    let mut h = canvas(1.);
    let desktop = h.app.desktop;
    h.app.selection.windows = vec![desktop];
    h.click_at((100., 100.));
    h.settle();
    let original = h.get(Role::Button, "上下移动工具栏").center();
    assert!(original.1 > 120.);
    h.click(Role::Button, "马赛克");
    h.click_at(original);
    h.settle();
    assert!(h.get(Role::Button, "上下移动工具栏").center().1 < 120.);
    assert!(h.app.selection.annotations().is_empty());
    h.drag_at(original, (399., 239.));
    h.settle();
    let [Annotation::Mosaic(mask)] = h.app.selection.annotations() else {
        panic!("expected a mask at the bottom edge")
    };
    assert_eq!(mask.end(), desktop.end());
    assert_eq!(mask.origin(), desktop_point(desktop, 1., original).unwrap());
    h.click(Role::Button, "上下移动工具栏");
    h.settle();
    h.drag_at((40., 45.), (0., 0.));
    h.settle();
    assert!(matches!(h.app.selection.annotations().last(),
        Some(Annotation::Mosaic(mask)) if mask.origin() == desktop.origin() &&
        mask.end() == (-359, 6)));
    assert_eq!(h.app.selection.area, Some(desktop));
}

#[test]
fn one_mask_stays_aligned_across_a_negative_origin_and_two_display_scales() {
    let _locale = crate::i18n::test_locale("en-US");
    let mut left = canvas(1.25);
    let mut right = canvas(1.5);
    let second = DesktopRect::new(0, -40, 600, 360).unwrap();
    right.app.desktop = second;
    left.app.selection = Selection::new(vec![left.app.desktop, second], vec![]).unwrap();
    left.drag_at((280., 32.), (440., 120.));
    left.settle();
    left.click(Role::Button, "Mosaic");
    left.drag_at((380., 60.), (427., 88.));
    left.settle();
    let [Annotation::Mosaic(mask)] = left.app.selection.annotations() else {
        panic!("expected a mark across the seam")
    };
    assert_eq!(*mask, DesktopRect::new(-25, 35, 60, 36).unwrap());
    let seam = left.snapshot().pixels[80 * 500 + 499] & 0xffffff;
    assert_eq!(seam, 0x343d4d);

    // Paint the same session through the adjacent display's independent CPUI context.
    right.app.selection = left.app.selection;
    right.frame();
    right.settle();
    assert!(right.find(Role::Button, "Edit").is_none());
    assert_eq!(right.snapshot().pixels[80 * 600] & 0xffffff, seam);
    assert_ne!(right.snapshot().pixels[80 * 600 + 34] & 0xffffff, 0xc06030);
    assert_eq!(right.snapshot().pixels[80 * 600 + 35] & 0xffffff, 0xc06030);
}

#[test]
fn silent_recording_requires_an_unmarked_single_display_region_and_a_new_mp4() {
    let _locale = crate::i18n::test_locale("en-US");
    let mut h = selected_canvas();
    let area = h.app.selection.area.unwrap();
    for path in [None, Some("wrong.png"), Some("capture")] {
        let (id, dialog) = h.click(Role::Button, "Record region").file_dialog.unwrap();
        assert_eq!(dialog.filters[0].extensions, ["mp4"]);
        h.ctx.input.file_dialog = Some((id, path.into_iter().map(Into::into).collect()));
        h.frame();
        h.settle();
        if path != Some("capture") {
            assert_eq!(h.app.selection.decision(), None);
        }
    }
    assert_eq!(
        h.app.selection.decision(),
        Some(Decision::Record(area, "capture.mp4".into()))
    );
    h.app.selection.retry(io::ErrorKind::AlreadyExists);
    h.frame();
    h.settle();
    assert_eq!(h.app.selection.area, Some(area));
    let mut h = selected_canvas();
    h.click(Role::Button, "Mosaic");
    h.drag_at((120., 42.), (160., 90.));
    h.settle();
    h.click(Role::Button, "Mosaic");
    h.settle();
    assert!(matches!(
        h.app.selection.annotations(),
        [Annotation::Mosaic(_)]
    ));
    assert!(h.click(Role::Button, "Record region").file_dialog.is_none());
    assert_eq!(h.app.selection.decision(), None);
    let mut h = selected_canvas();
    h.app.selection.area = DesktopRect::new(-160, 0, 200, 110);
    h.frame();
    h.settle();
    assert!(h.click(Role::Button, "Record region").file_dialog.is_none());
    assert_eq!(h.app.selection.decision(), None);
}
