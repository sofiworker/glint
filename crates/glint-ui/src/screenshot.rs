//! Manual regions and optional window snapping on a frozen desktop.

mod drag;
mod markup;
mod paint;
mod toolbar;
pub use paint::AnnotationView;

#[cfg(test)]
mod tests;

use cpui::{Color, CursorIcon, Frame, Key, Rect, Response, Sizing, Ui, t};
use drag::{Drag, Edge, Mode};
use glint_core::image::{Annotation, DesktopRect};
use glint_media::PixelFrame;
use markup::Markup;
use std::{io, path::PathBuf};
use toolbar::Toolbar;

/// A released area can be opened in the viewer or published directly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Cancel,
    Edit(DesktopRect),
    Copy(DesktopRect),
    Save(DesktopRect, PathBuf),
    /// Request a separate live recording. The frozen pixels are never sent to the recorder.
    Record(DesktopRect, PathBuf),
}

enum Failure {
    BusyClipboard,
    Copy,
    ExistingFile,
    Save,
    Compose,
    Recording,
}

/// All overlays share the same physical selection. Only the originating window
/// drives a drag, including when the captured pointer moves onto a second screen.
pub struct Selection {
    displays: Vec<DesktopRect>,
    bounds: DesktopRect,
    windows: Vec<DesktopRect>,
    preview: Option<(u32, DesktopRect)>,
    drag: Option<Drag>,
    area: Option<DesktopRect>,
    revision: u64,
    decision: Option<Decision>,
    toolbar_at_top: bool,
    markup: Markup,
    choosing: Option<(u32, toolbar::Destination)>,
    failure: Option<Failure>,
}

impl Selection {
    /// Builds a session from physical displays and front-to-back window bounds.
    /// Returns `None` for an empty desktop. Windows are clipped to the visible desktop.
    pub fn new(displays: Vec<DesktopRect>, windows: Vec<DesktopRect>) -> Option<Self> {
        let bounds = displays.iter().copied().reduce(DesktopRect::enclosing)?;
        let windows = windows
            .into_iter()
            .filter_map(|window| {
                displays
                    .iter()
                    .filter_map(|display| display.intersection(window))
                    .reduce(DesktopRect::enclosing)
            })
            .collect();
        Some(Self {
            displays,
            bounds,
            windows,
            preview: None,
            drag: None,
            area: None,
            revision: 0,
            decision: None,
            toolbar_at_top: false,
            markup: Markup::default(),
            choosing: None,
            failure: None,
        })
    }

    /// Returns the pending action while the application prepares its result.
    pub fn decision(&self) -> Option<Decision> {
        self.decision.clone()
    }

    /// Only committed marks participate in composition. Drafts and undone marks stay local.
    pub fn annotations(&self) -> &[Annotation] {
        self.markup.history.visible()
    }

    /// Keeps the selection and its history available for another attempt.
    pub fn retry(&mut self, kind: io::ErrorKind) {
        self.failure = Some(match (&self.decision, kind) {
            (Some(Decision::Copy(_)), io::ErrorKind::ResourceBusy) => Failure::BusyClipboard,
            (Some(Decision::Copy(_)), _) => Failure::Copy,
            (Some(Decision::Save(..) | Decision::Record(..)), io::ErrorKind::AlreadyExists) => {
                Failure::ExistingFile
            }
            (Some(Decision::Save(..)), _) => Failure::Save,
            (Some(Decision::Record(..)), _) => Failure::Recording,
            _ => Failure::Compose,
        });
        self.decision = None;
    }

    /// Cancels the entire selection even if only one window was closed.
    pub fn cancel(&mut self) {
        self.decision = Some(Decision::Cancel);
    }

    fn visible(&self, area: DesktopRect) -> bool {
        self.displays
            .iter()
            .any(|display| display.intersection(area).is_some())
    }

    fn shown(&self) -> Option<DesktopRect> {
        self.area.or(self.preview.map(|(_, area)| area))
    }

    /// Places one toolbar on the screen with the largest visible part of the selection.
    fn toolbar(&self, desktop: DesktopRect, scale: f32, size: (f32, f32)) -> Option<Toolbar> {
        if self.drag.is_some() || self.markup.drawing() {
            return None;
        }
        let area = self.area?;
        let (owner, visible) = self
            .displays
            .iter()
            .filter_map(|display| Some((*display, display.intersection(area)?)))
            .max_by_key(|(_, part)| {
                let size = part.size();
                u64::from(size.width.get()) * u64::from(size.height.get())
            })?;
        if owner != desktop {
            return None;
        }
        let (x, y) = desktop.origin();
        let right = visible.end().0.abs_diff(x) as f32 / scale;
        let top = visible.origin().1.abs_diff(y) as f32 / scale;
        let bottom = visible.end().1.abs_diff(y) as f32 / scale;
        // Keep the bar clear of the resize handles, even along the taskbar edge.
        let margin = 12.;
        let available = size.0 - 2. * margin;
        let (width, height) = if available >= 680. {
            (680., 46.)
        } else if available >= 360. {
            (available.min(400.), 82.)
        } else {
            (available.max(1.), 118.)
        };
        let (y, movable) = if bottom + height + 2. * margin <= size.1 {
            (bottom + margin, false)
        } else if top >= height + 2. * margin {
            (top - height - margin, false)
        } else if self.toolbar_at_top {
            (margin, true)
        } else {
            ((size.1 - margin - height).max(0.), true)
        };
        let width = if movable {
            (width + 40.).min(available.max(1.))
        } else {
            width
        };
        let left = (right - width).clamp(margin, (size.0 - margin - width).max(margin));
        Some(Toolbar {
            bounds: Rect::new(left, y, width, height),
            movable,
        })
    }

    fn pointer(&mut self, ui: &mut Ui<'_>, canvas: &Response, tag: u32, desktop: DesktopRect) {
        let scale = ui.scale_factor();
        let input = ui.input();
        let local = input.pointer;
        let point = local.and_then(|local| desktop_point(desktop, scale, local));
        let on_bar = self
            .toolbar(desktop, scale, ui.window_size())
            .zip(local)
            .is_some_and(|(bar, (x, y))| bar.bounds.contains(x, y));
        let hovered = !on_bar && (canvas.hovered() || canvas.pressed() || canvas.clicked());
        let on_screen = point.filter(|&point| hovered && contains(desktop, point));

        if let Some(area) = self.area
            && self.markup.locked()
        {
            if self.markup.pointer(
                ui,
                tag,
                area,
                point,
                on_screen.is_some(),
                canvas.double_clicked(),
            ) {
                self.decision = Some(Decision::Edit(area));
            }
            return;
        }

        if let Some(point) = on_screen
            && self.drag.is_none()
        {
            let mode = Mode::hit(self.area, point, scale);
            if input.pressed && !input.cancel {
                self.drag = Some(Drag {
                    owner: tag,
                    start: point,
                    moved: false,
                    original: self.area,
                    mode,
                });
                self.preview = None;
            } else if self.area.is_none() {
                self.preview = drag::window_at(&self.windows, point).map(|area| (tag, area));
            }
        } else if self.preview.is_some_and(|(owner, _)| owner == tag) {
            self.preview = None;
        }

        if let Some(mut drag) = self.drag.filter(|drag| drag.owner == tag) {
            if input.cancel || (input.released && point.is_none()) {
                self.drag = None;
                self.area = drag.original;
            } else if let Some(point) = point
                && (input.down || input.released)
            {
                // Returning to the press point after drawing must not snap to a window.
                drag.moved |= point != drag.start;
                let updated = if input.released && !drag.moved && drag.mode == Mode::Draw {
                    drag::window_at(&self.windows, point)
                } else {
                    drag.update(point, self.bounds)
                };
                // A move into an empty gap cannot turn the entire result black.
                if updated.is_none_or(|area| self.visible(area)) {
                    self.area = updated;
                }
                self.drag = (!input.released).then_some(drag);
                if input.released
                    && !drag.moved
                    && canvas.double_clicked()
                    && drag.mode == Mode::Move
                {
                    self.decision = self.area.map(Decision::Edit);
                }
            }
        }
        if let Some(drag) = self.drag {
            ui.set_cursor(drag.mode.cursor());
        } else if let Some(point) = on_screen {
            ui.set_cursor(Mode::hit(self.area, point, scale).cursor());
        } else if !on_bar {
            ui.set_cursor(CursorIcon::Crosshair);
        }
    }

    fn keyboard(&mut self, ui: &mut Ui<'_>, tag: u32) {
        if self.drag.is_some() || self.markup.drawing() || self.markup.typing() {
            return;
        }
        let Some(area) = self.area else { return };
        if self.shortcut(ui, tag, area) {
            return;
        }
        if ui.key_pressed(Key::Enter) {
            self.decision = Some(Decision::Edit(area));
            return;
        }
        if self.markup.locked() {
            return;
        }
        for (key, dx, dy) in [
            (Key::Left, -1, 0),
            (Key::Right, 1, 0),
            (Key::Up, 0, -1),
            (Key::Down, 0, 1),
        ] {
            if !ui.key_pressed(key) {
                continue;
            }
            let mode = if ui.input().shift {
                Mode::Resize(Edge::High, Edge::High)
            } else {
                Mode::Move
            };
            if let Some(next) = drag::adjust(area, mode, (dx, dy), self.bounds)
                && self.visible(next)
            {
                self.area = Some(next);
            }
            break;
        }
    }

    /// Uses a distinct custom paint tag for each source and a shared physical selection.
    pub fn show(&mut self, ui: &mut Ui<'_>, tag: u32, desktop: DesktopRect) {
        let previous_area = self.area;
        let previous_markup = self.markup.revision;
        let before = self.visual_state();
        ui.stack().fill().children(|ui| {
            let canvas = ui
                .custom_area(tag, Sizing::FILL, Sizing::FILL)
                .revision(self.revision)
                .track_pointer()
                .focusable()
                .aria_role(cpui::accesskit::Role::Image)
                .aria_label(t!("screenshot-selection"))
                .response();
            if let Some(decision) = &self.decision {
                let message = match decision {
                    Decision::Copy(_) => Some(t!("markup-copying")),
                    Decision::Save(..) => Some(t!("saving-copy")),
                    _ => None,
                };
                if let Some(message) = message {
                    ui.row()
                        .center()
                        .justify_self_center()
                        .self_center()
                        .px(14)
                        .py(8)
                        .rounded_lg()
                        .bg_surface()
                        .children(|ui| {
                            ui.text(message);
                        });
                }
                return;
            }
            if self.choosing.is_some() {
                self.save_outcome(ui, tag);
                return;
            }
            if ui.input().secondary || ui.key_pressed(Key::Escape) {
                if !self.markup.cancel_draft() {
                    self.cancel();
                }
                return;
            }
            if !self.markup.typing() {
                self.pointer(ui, &canvas, tag, desktop);
            }
            if self.markup.typing() {
                self.markup.text_entry(ui, tag, desktop);
                return;
            }
            if let Some(area) = self.area
                && self.drag.is_none()
            {
                if let Some(bar) = self.toolbar(desktop, ui.scale_factor(), ui.window_size()) {
                    // Report failures beside the active selection on the opposite
                    // edge, leaving Copy and Save available for immediate retry.
                    ui.set_toast_position(
                        if bar.bounds.y + bar.bounds.h * 0.5 > ui.window_size().1 * 0.5 {
                            cpui::ToastPosition::TopCenter
                        } else {
                            cpui::ToastPosition::BottomCenter
                        },
                    );
                    if let Some(failure) = self.failure.take() {
                        ui.toast(match failure {
                            Failure::BusyClipboard => t!("markup-clipboard-busy"),
                            Failure::Copy => t!("markup-copy-failed"),
                            Failure::ExistingFile => t!("save-conflict"),
                            Failure::Save => t!("save-failed"),
                            Failure::Recording => t!("record-failed"),
                            Failure::Compose => t!("markup-failed"),
                        })
                        .danger();
                    }
                    self.controls(ui, bar, area, tag);
                }
            } else {
                self.hint(ui, desktop);
            }
            // A toolbar action must consume Enter before the canvas shortcut.
            if self.decision.is_none()
                && self.choosing.is_none()
                && previous_markup == self.markup.revision
            {
                self.keyboard(ui, tag);
            }
        });
        if self.area != previous_area && !self.markup.locked() {
            // A redo after moving the crop would put a mask over the wrong pixels.
            self.markup.history.clear();
        }
        if before != self.visual_state() {
            self.revision = self.revision.wrapping_add(1);
            ui.waker().wake();
            ui.request_repaint();
        }
    }

    fn visual_state(&self) -> impl PartialEq + use<> {
        (
            self.area,
            self.preview,
            self.drag.is_some(),
            self.decision.is_some(),
            self.markup.revision,
            self.choosing,
        )
    }

    fn hint(&self, ui: &mut Ui<'_>, desktop: DesktopRect) {
        let area = self.shown();
        let near_top = area
            .and_then(|area| area.intersection(desktop))
            .is_some_and(|area| {
                area.origin().1.abs_diff(desktop.origin().1) < desktop.size().height.get() / 2
            });
        let hint = ui
            .row()
            .justify_self_center()
            .items_center()
            .gap(12)
            .px(14)
            .py(8)
            .rounded_lg()
            .bg_surface()
            .tabular_nums(true);
        let hint = if near_top {
            hint.self_end().mb(18)
        } else {
            hint.self_start().mt(18)
        };
        hint.children(|ui| {
            if let Some(area) = area {
                let size = area.size();
                ui.text(format_args!("{} × {} px", size.width, size.height))
                    .font_medium();
            }
            if self.preview.is_some() {
                ui.text(t!("screenshot-window")).muted();
            } else if area.is_none() {
                ui.text(t!("screenshot-start")).muted();
            }
        });
    }

    /// Paints the frozen RGBA8 source, masking only pixels outside the preview or selection.
    /// The outline and hint never modify the pixels sent to the editor.
    pub fn paint(
        &self,
        frame: &mut Frame<'_>,
        rect: Rect,
        desktop: DesktopRect,
        image: &PixelFrame,
    ) {
        let size = image.size();
        if let Some(pixels) = image.rgba8() {
            frame.pixels_scaled(rect, size.width.get(), size.height.get(), pixels, rect);
        }
        let dim = Color::hex(0x000000).alpha(0.5);
        let Some((area, visible)) = self
            .shown()
            .and_then(|area| Some((area, area.intersection(desktop)?)))
        else {
            frame.rect(rect, dim);
            return;
        };
        let (ox, oy) = desktop.origin();
        let (x, y) = visible.origin();
        let (right, bottom) = visible.end();
        let sx = rect.w / size.width.get() as f32;
        let sy = rect.h / size.height.get() as f32;
        let selected = Rect::new(
            rect.x + x.abs_diff(ox) as f32 * sx,
            rect.y + y.abs_diff(oy) as f32 * sy,
            right.abs_diff(x) as f32 * sx,
            bottom.abs_diff(y) as f32 * sy,
        );
        for mask in [
            Rect::new(rect.x, rect.y, rect.w, selected.y - rect.y),
            Rect::new(
                rect.x,
                selected.bottom(),
                rect.w,
                rect.bottom() - selected.bottom(),
            ),
            Rect::new(rect.x, selected.y, selected.x - rect.x, selected.h),
            Rect::new(
                selected.right(),
                selected.y,
                rect.right() - selected.right(),
                selected.h,
            ),
        ] {
            if mask.w > 0. && mask.h > 0. {
                frame.rect(mask, dim);
            }
        }
        if self.area.is_some() {
            let view = AnnotationView::overlay(desktop, rect, selected, frame.scale());
            self.markup.paint(frame, view);
        }
        // Draw only real edges, so a selection spanning multiple screens has no internal seams.
        let white = Color::hex(0xffffff);
        let (w, h) = (selected.w.min(2.), selected.h.min(2.));
        if y == area.origin().1 {
            frame.rect(Rect::new(selected.x, selected.y, selected.w, h), white);
        }
        if bottom == area.end().1 {
            frame.rect(
                Rect::new(selected.x, selected.bottom() - h, selected.w, h),
                white,
            );
        }
        if x == area.origin().0 {
            frame.rect(Rect::new(selected.x, selected.y, w, selected.h), white);
        }
        if right == area.end().0 {
            frame.rect(
                Rect::new(selected.right() - w, selected.y, w, selected.h),
                white,
            );
        }
        if self.area.is_some() && self.drag.is_none() && !self.markup.locked() {
            handles(frame, rect, desktop, area, sx, sy);
        }
    }
}

// Use the full selection to locate handles. Clipping first would put extra handles
// at the join between two monitors and move the midpoints during a cross-screen drag.
fn handles(
    frame: &mut Frame<'_>,
    rect: Rect,
    desktop: DesktopRect,
    area: DesktopRect,
    sx: f32,
    sy: f32,
) {
    let (ox, oy) = desktop.origin();
    let (left, top) = area.origin();
    let (right, bottom) = area.end();
    let xs = [left, left.midpoint(right), right];
    let ys = [top, top.midpoint(bottom), bottom];
    for (col, x) in xs.into_iter().enumerate() {
        for (row, y) in ys.into_iter().enumerate() {
            if (col == 1 && row == 1)
                || (col == 1 && left.abs_diff(right) as f32 * sx < 32.)
                || (row == 1 && top.abs_diff(bottom) as f32 * sy < 32.)
                || !(ox..=desktop.end().0).contains(&x)
                || !(oy..=desktop.end().1).contains(&y)
            {
                continue;
            }
            let cx = rect.x + x.abs_diff(ox) as f32 * sx;
            let cy = rect.y + y.abs_diff(oy) as f32 * sy;
            frame.rounded(
                Rect::new(cx - 5., cy - 5., 10., 10.),
                3.,
                Color::hex(0x334155),
            );
            frame.rounded(
                Rect::new(cx - 4., cy - 4., 8., 8.),
                2.,
                Color::hex(0xffffff),
            );
        }
    }
}

fn contains(desktop: DesktopRect, (x, y): (i32, i32)) -> bool {
    let (left, top) = desktop.origin();
    let (right, bottom) = desktop.end();
    (left..right).contains(&x) && (top..bottom).contains(&y)
}

fn desktop_point(desktop: DesktopRect, scale: f32, point: (f32, f32)) -> Option<(i32, i32)> {
    let (x, y) = desktop.origin();
    let coordinate = |origin: i32, logical: f32| {
        let physical = f64::from(origin) + f64::from(logical) * f64::from(scale);
        (physical.is_finite() && physical >= i32::MIN as f64 && physical <= i32::MAX as f64)
            .then_some(physical.round() as i32)
    };
    Some((coordinate(x, point.0)?, coordinate(y, point.1)?))
}
