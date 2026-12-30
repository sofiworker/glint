//! The live selection and the background export replay the same draw commands.

use cpui::{Color, Font, Frame, LineCap, LineJoin, Path, Rect, Stroke, StrokeStyle};
use glint_core::image::{Annotation, DesktopPoint, DesktopRect};

/// Maps physical desktop positions to the current overlay or output tile.
/// The clip excludes pixels outside the selection.
#[derive(Clone, Copy)]
pub struct AnnotationView {
    origin: DesktopPoint,
    clip: Rect,
    offset: (f32, f32),
    scale: f32,
}

impl AnnotationView {
    /// An unscaled export tile whose top-left pixel is at `origin` on the desktop.
    #[must_use]
    pub fn tile(origin: DesktopPoint, bounds: Rect) -> Self {
        Self {
            origin,
            clip: bounds,
            offset: (0., 0.),
            scale: 1.,
        }
    }

    pub(super) fn overlay(desktop: DesktopRect, rect: Rect, clip: Rect, scale: f32) -> Self {
        Self {
            origin: desktop.origin(),
            clip,
            offset: (rect.x, rect.y),
            scale: 1. / scale,
        }
    }

    fn point(self, (x, y): DesktopPoint) -> (f32, f32) {
        let delta = |p: i32, o: i32| (i64::from(p) - i64::from(o)) as f32 * self.scale;
        (
            self.offset.0 + delta(x, self.origin.0),
            self.offset.1 + delta(y, self.origin.1),
        )
    }

    fn rect(self, area: DesktopRect) -> Rect {
        let (x, y) = self.point(area.origin());
        let (right, bottom) = self.point(area.end());
        Rect::new(x, y, right - x, bottom - y)
    }

    /// Paints only the marks in the requested clip, with no UI chrome or freeze buffer.
    pub fn paint(self, frame: &mut Frame<'_>, marks: &[Annotation]) {
        frame.within(self.clip, |frame| {
            for mark in marks {
                match mark {
                    Annotation::Rectangle(area, ink) => {
                        let rect = self.rect(*area);
                        frame.stroke_rounded(
                            rect,
                            0.,
                            StrokeStyle::new(self.width()),
                            Color::hex(*ink),
                            self.clip,
                        );
                    }
                    Annotation::Arrow(a, b, ink) => self.arrow(frame, *a, *b, Color::hex(*ink)),
                    Annotation::Pen(points, ink) => self.pen(frame, points, *ink),
                    Annotation::Label(point, text, ink) => self.label(frame, *point, text, *ink),
                    Annotation::Mosaic(area) => self.mosaic(frame, *area),
                }
            }
        });
    }

    // Keep strokes three source pixels wide even when the gesture crosses a DPI seam.
    fn width(self) -> f32 {
        3. * self.scale
    }

    pub(super) fn pen(self, frame: &mut Frame<'_>, points: &[DesktopPoint], ink: u32) {
        let Some((&first, rest)) = points.split_first() else {
            return;
        };
        let (x, y) = self.point(first);
        let width = self.width();
        if rest.is_empty() {
            frame.within(self.clip, |frame| {
                frame.rounded(
                    Rect::new(x - width / 2., y - width / 2., width, width),
                    width / 2.,
                    Color::hex(ink),
                );
            });
            return;
        }
        let mut path = Path::new();
        path.move_to(x, y);
        for &point in rest {
            let (x, y) = self.point(point);
            path.line_to(x, y);
        }
        let style = StrokeStyle::new(width)
            .cap(LineCap::Round)
            .join(LineJoin::Round);
        frame.stroke_path(&path, style, Color::hex(ink), self.clip);
    }

    fn arrow(self, frame: &mut Frame<'_>, a: DesktopPoint, b: DesktopPoint, color: Color) {
        let (x, y) = self.point(a);
        let (u, v) = self.point(b);
        let (dx, dy) = (u - x, v - y);
        let distance = dx.hypot(dy);
        if distance == 0. {
            return;
        }
        let length = (self.width() * 5.).min(distance * 0.65);
        let (tx, ty) = (dx * length / distance, dy * length / distance);
        let (base_x, base_y) = (u - tx, v - ty);
        frame.stroke(
            &[Stroke::Line(x, y, base_x + tx * 0.2, base_y + ty * 0.2)],
            self.width(),
            color,
            self.clip,
        );
        frame.polygon(
            &[
                (u, v),
                (base_x - ty * 0.46, base_y + tx * 0.46),
                (base_x + ty * 0.46, base_y - tx * 0.46),
            ],
            color,
            self.clip,
        );
    }

    pub(super) fn label(self, frame: &mut Frame<'_>, point: DesktopPoint, text: &str, ink: u32) {
        let (x, y) = self.point(point);
        let font = Font::ui(22. * self.scale);
        let baseline = y + 21. * self.scale;
        frame.text(
            font,
            (x + self.scale, baseline + self.scale),
            text,
            Color::hex(0).alpha(0.55),
            self.clip,
        );
        frame.text(font, (x, baseline), text, Color::hex(ink), self.clip);
    }

    fn mosaic(self, frame: &mut Frame<'_>, area: DesktopRect) {
        // A source-independent opaque pattern avoids leaking even the average color
        // of a small secret. Align it to the mark, across both displays and export tiles.
        const PATTERN: [u8; 64] = [
            64, 74, 90, 255, 90, 101, 119, 255, 52, 61, 77, 255, 76, 87, 103, 255, 84, 95, 112,
            255, 49, 58, 74, 255, 74, 85, 103, 255, 95, 106, 124, 255, 54, 63, 79, 255, 80, 91,
            108, 255, 101, 112, 130, 255, 62, 72, 88, 255, 100, 111, 128, 255, 69, 80, 98, 255, 58,
            67, 83, 255, 86, 97, 114, 255,
        ];
        let rect = self.rect(area);
        let clip = rect.intersect(self.clip);
        if clip.w <= 0. || clip.h <= 0. {
            return;
        }
        let tile = 48. * self.scale;
        let tiles = |start: f32, end: f32, base: f32| {
            let first = ((start - base) / tile).floor() as u32;
            let last = ((end - base) / tile).ceil() as u32;
            first..last
        };
        // Keep the redaction fully opaque even for fractional logical coordinates.
        frame.rect(clip, Color::hex(0x404a5a));
        for row in tiles(clip.y, clip.bottom(), rect.y) {
            let y = rect.y + row as f32 * tile;
            for column in tiles(clip.x, clip.right(), rect.x) {
                let x = rect.x + column as f32 * tile;
                frame.pixels_scaled(Rect::new(x, y, tile, tile), 4, 4, &PATTERN, clip);
            }
        }
    }
}
