//! Crop interaction stays in source pixels across window and DPI changes.

use super::{Action, CropRect, IMAGE_VIEW_TAG, Photo, PixelSize, actions, divider, raster, tool};
use cpui::{Color, CursorIcon, Frame, Key, Rect, Sizing, Ui, t};
use cpui_icons::IconName;

pub(super) struct Crop {
    source: PixelSize,
    region: CropRect,
    drag: Option<Drag>,
}

#[derive(Clone, Copy)]
struct Drag {
    start: (u32, u32),
    original: CropRect,
    mode: Mode,
}

#[derive(Clone, Copy)]
enum Mode {
    Draw,
    Move,
    Resize(Edge, Edge),
}

#[derive(Clone, Copy, PartialEq)]
enum Edge {
    Start,
    End,
    None,
}

impl Edge {
    fn near(point: f32, start: f32, end: f32) -> Self {
        let a = (point - start).abs();
        let b = (point - end).abs();
        if a.min(b) > 8. {
            Self::None
        } else if a < b {
            Self::Start
        } else {
            Self::End
        }
    }

    fn adjust(self, start: u32, length: u32, point: u32) -> (u32, u32) {
        let end = start + length;
        match self {
            Self::Start => (point.min(end - 1), end),
            Self::End => (start, point.max(start + 1)),
            Self::None => (start, end),
        }
    }
}

impl Mode {
    fn cursor(self) -> CursorIcon {
        match self {
            Self::Draw => CursorIcon::Crosshair,
            Self::Move => CursorIcon::Move,
            Self::Resize(Edge::None, _) => CursorIcon::ResizeVertical,
            Self::Resize(_, Edge::None) => CursorIcon::ResizeHorizontal,
            Self::Resize(x, y) if x == y => CursorIcon::ResizeNwse,
            Self::Resize(..) => CursorIcon::ResizeNesw,
        }
    }
}

impl Crop {
    pub(super) fn new(source: PixelSize) -> Self {
        Self {
            source,
            region: CropRect {
                x: 0,
                y: 0,
                size: source,
            },
            drag: None,
        }
    }

    /// Leave space for the handles and the bottom row even on a portrait image.
    pub(super) fn placement(&self, canvas: Rect, dpi: f32) -> Option<(Rect, PixelSize)> {
        let w = self.source.width.get() as f32;
        let h = self.source.height.get() as f32;
        let available = Rect::new(
            canvas.x + 16.,
            canvas.y + 16.,
            canvas.w - 32.,
            canvas.h - 88.,
        );
        let scale = (available.w / w).min(available.h / h);
        if scale <= 0. {
            return None;
        }
        let width = w * scale;
        let height = h * scale;
        let x = (available.w - width) / 2.;
        let y = (available.h - height) / 2.;
        Some(raster::placement(available, (x, y, width, height), dpi))
    }

    fn selection(&self, image: Rect) -> Rect {
        let sx = image.w / self.source.width.get() as f32;
        let sy = image.h / self.source.height.get() as f32;
        Rect::new(
            image.x + self.region.x as f32 * sx,
            image.y + self.region.y as f32 * sy,
            self.region.size.width.get() as f32 * sx,
            self.region.size.height.get() as f32 * sy,
        )
    }

    fn hit(&self, image: Rect, (x, y): (f32, f32)) -> Option<Mode> {
        let r = self.selection(image);
        if x >= r.x - 8. && x <= r.right() + 8. && y >= r.y - 8. && y <= r.bottom() + 8. {
            let horizontal = Edge::near(x, r.x, r.right());
            let vertical = Edge::near(y, r.y, r.bottom());
            if horizontal != Edge::None || vertical != Edge::None {
                return Some(Mode::Resize(horizontal, vertical));
            }
            if self.region.size != self.source {
                return Some(Mode::Move);
            }
        }
        image.contains(x, y).then_some(Mode::Draw)
    }

    fn move_by(&mut self, original: CropRect, dx: i32, dy: i32) {
        let max_x = self.source.width.get() - original.size.width.get();
        let max_y = self.source.height.get() - original.size.height.get();
        self.region.x = original.x.saturating_add_signed(dx).min(max_x);
        self.region.y = original.y.saturating_add_signed(dy).min(max_y);
    }

    fn update_drag(&mut self, drag: Drag, (x, y): (u32, u32)) {
        let (x0, y0) = drag.start;
        let r = drag.original;
        // A click within the handle's hit area must not trim the photo.
        if (x, y) == drag.start {
            self.region = r;
            return;
        }
        let ((left, right), (top, bottom)) = match drag.mode {
            Mode::Draw => ((x.min(x0), x.max(x0)), (y.min(y0), y.max(y0))),
            Mode::Move => {
                self.move_by(r, x as i32 - x0 as i32, y as i32 - y0 as i32);
                return;
            }
            Mode::Resize(horizontal, vertical) => (
                horizontal.adjust(r.x, r.size.width.get(), x),
                vertical.adjust(r.y, r.size.height.get(), y),
            ),
        };
        if let Some(size) = PixelSize::new(right - left, bottom - top) {
            self.region = CropRect {
                x: left,
                y: top,
                size,
            };
        } else {
            self.region = r;
        }
    }

    fn interact(&mut self, ui: &mut Ui<'_>, image: Rect, hovered: bool) {
        let input = ui.input();
        let mut cursor = None;
        if let Some((x, y)) = input.pointer
            && !input.cancel
        {
            let pixel = |fraction: f32, length: u32| {
                ((fraction.clamp(0., 1.) * length as f32).round() as u32).min(length)
            };
            let point = (
                pixel((x - image.x) / image.w, self.source.width.get()),
                pixel((y - image.y) / image.h, self.source.height.get()),
            );
            if hovered && let Some(mode) = self.hit(image, (x, y)) {
                cursor = Some(mode.cursor());
                if input.pressed {
                    self.drag = Some(Drag {
                        start: point,
                        original: self.region,
                        mode,
                    });
                }
            }
            if let Some(drag) = self.drag {
                cursor = Some(drag.mode.cursor());
                self.update_drag(drag, point);
            }
        }
        if !input.down || input.cancel {
            self.drag = None;
        }
        if let Some(cursor) = cursor {
            ui.set_cursor(cursor);
        }
        for (key, dx, dy) in [
            (Key::Left, -1, 0),
            (Key::Right, 1, 0),
            (Key::Up, 0, -1),
            (Key::Down, 0, 1),
        ] {
            if !ui.key_pressed(key) || self.drag.is_some() {
                continue;
            }
            if ui.input().shift {
                let r = self.region;
                let w = r
                    .size
                    .width
                    .get()
                    .saturating_add_signed(dx)
                    .min(self.source.width.get() - r.x);
                let h = r
                    .size
                    .height
                    .get()
                    .saturating_add_signed(dy)
                    .min(self.source.height.get() - r.y);
                if let Some(size) = PixelSize::new(w, h) {
                    self.region.size = size;
                }
            } else {
                self.move_by(self.region, dx, dy);
            }
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui<'_>,
        photo: &mut Photo,
        revision: &mut u64,
        prepare_native: bool,
    ) -> Option<Action> {
        let canvas = ui
            .custom_area(IMAGE_VIEW_TAG, Sizing::FILL, Sizing::FILL)
            .revision(*revision)
            .track_pointer()
            .focusable()
            .aria_role(cpui::accesskit::Role::Image)
            .aria_label(format_args!(
                "{} · {} · {}",
                photo.name,
                t!("crop-image"),
                t!("crop-hint")
            ))
            .response();
        let before = self.region;
        if let Some((image, target)) = self.placement(canvas.rect(), ui.scale_factor()) {
            photo.raster.schedule(
                ui,
                target,
                &photo.image,
                image,
                canvas.rect(),
                prepare_native,
            );
            if !super::modal_open(ui) {
                self.interact(ui, image, canvas.hovered());
            }
        }
        let mut action = None;
        ui.container(actions::panel(ui.theme(), 1.))
            .self_end()
            .justify_self_center()
            .mb(14)
            .items_center()
            .gap(4)
            .p(5)
            .px(7)
            .tabular_nums(true)
            .children(|ui| {
                if ui
                    .button("1:1")
                    .aria_label(t!("crop-square"))
                    .tooltip(t!("crop-square"))
                    .ghost()
                    .clicked()
                {
                    let w = self.source.width.get();
                    let h = self.source.height.get();
                    let side = self.source.width.min(self.source.height);
                    self.region = CropRect {
                        x: (w - side.get()) / 2,
                        y: (h - side.get()) / 2,
                        size: PixelSize {
                            width: side,
                            height: side,
                        },
                    };
                }
                if tool(ui, IconName::RotateCcw, &t!("crop-reset")) {
                    *self = Self::new(self.source);
                }
                divider(ui);
                let size = self.region.size;
                ui.text(format_args!("{} × {} px", size.width, size.height))
                    .text_sm()
                    .w(108)
                    .text_align(cpui::Align::Center);
                divider(ui);
                let (cancel, apply) = if ui.window_size().0 < 440. {
                    let cancel = tool(ui, IconName::Close, &t!("crop-cancel"));
                    let apply = ui
                        .button(t!("crop-apply"))
                        .primary()
                        .icon(IconName::Check)
                        .icon_only()
                        .tooltip(t!("crop-apply"))
                        .clicked();
                    (cancel, apply)
                } else {
                    let cancel = ui.button(t!("crop-cancel")).ghost().clicked();
                    let apply = ui.button(t!("crop-apply")).primary().clicked();
                    (cancel, apply)
                };
                if super::modal_open(ui) {
                    return;
                }
                if cancel || ui.key_pressed(Key::Escape) {
                    action = Some(Action::CancelCrop);
                } else if apply || ui.key_pressed(Key::Enter) {
                    action = Some(if size == self.source {
                        Action::CancelCrop
                    } else {
                        Action::ApplyCrop(self.region)
                    });
                }
            });
        if before != self.region {
            *revision = revision.wrapping_add(1);
            ui.request_repaint();
        }
        action
    }

    pub(super) fn paint(&self, frame: &mut Frame<'_>, image: Rect) {
        let r = self.selection(image);
        let black = Color::hex(0x000000);
        let white = Color::hex(0xffffff);
        for mask in [
            Rect::new(image.x, image.y, image.w, r.y - image.y),
            Rect::new(image.x, r.bottom(), image.w, image.bottom() - r.bottom()),
            Rect::new(image.x, r.y, r.x - image.x, r.h),
            Rect::new(r.right(), r.y, image.right() - r.right(), r.h),
        ] {
            if mask.w > 0. && mask.h > 0. {
                frame.rect(mask, black.alpha(0.55));
            }
        }
        if r.w >= 48. && r.h >= 48. {
            for fraction in [1. / 3., 2. / 3.] {
                frame.rect(
                    Rect::new(r.x + r.w * fraction, r.y, 1., r.h),
                    white.alpha(0.48),
                );
                frame.rect(
                    Rect::new(r.x, r.y + r.h * fraction, r.w, 1.),
                    white.alpha(0.48),
                );
            }
        }
        for x in [r.x, r.right()] {
            frame.rect(Rect::new(x - 1., r.y, 3., r.h), black.alpha(0.35));
            frame.rect(Rect::new(x, r.y, 1., r.h), white);
        }
        for y in [r.y, r.bottom()] {
            frame.rect(Rect::new(r.x, y - 1., r.w, 3.), black.alpha(0.35));
            frame.rect(Rect::new(r.x, y, r.w, 1.), white);
        }
        for x in [r.x, r.right()] {
            for y in [r.y, r.bottom()] {
                frame.rounded(Rect::new(x - 5., y - 5., 10., 10.), 3., black.alpha(0.4));
                frame.rounded(Rect::new(x - 4., y - 4., 8., 8.), 2., white);
            }
        }
    }
}
