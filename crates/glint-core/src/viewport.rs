//! Image layout in logical pixels, with zoom measured in display pixels per source pixel.

use crate::image::PixelSize;

/// Persistent user intent. The default fits the image without enlarging it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Viewport {
    zoom: Option<f32>,
    offset: (f32, f32),
}

/// The visible image geometry for one canvas size and display scale.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// Top left and dimensions relative to the canvas in logical pixels.
    pub bounds: (f32, f32, f32, f32),
    /// Physical display pixels per source pixel.
    pub zoom: f32,
    canvas: (f32, f32),
    offset: (f32, f32),
    fit: f32,
}

impl Viewport {
    /// Recomputes fit and clamps the pan when canvas size or DPI changes.
    /// Returns `None` while the canvas has no usable area.
    pub fn layout(self, size: PixelSize, canvas: (f32, f32), dpi: f32) -> Option<Layout> {
        let (cw, ch) = canvas;
        if ![cw, ch, dpi].iter().all(|v| v.is_finite() && *v > 0.0) {
            return None;
        }
        let (w, h) = (
            size.width.get() as f32 / dpi,
            size.height.get() as f32 / dpi,
        );
        let fit = (cw / w).min(ch / h).min(1.0);
        let zoom = self.zoom.unwrap_or(fit);
        let (width, height) = (w * zoom, h * zoom);
        let offset = clamp_offset(self.offset, canvas, (width, height));
        let x = (cw - width) * 0.5 + offset.0;
        let y = (ch - height) * 0.5 + offset.1;
        Some(Layout {
            bounds: (x, y, width, height),
            zoom,
            canvas,
            offset,
            fit,
        })
    }

    /// Returns true while resizing the canvas also refits the image.
    pub fn is_fit(self) -> bool {
        self.zoom.is_none()
    }
}

fn clamp_offset((x, y): (f32, f32), (cw, ch): (f32, f32), (w, h): (f32, f32)) -> (f32, f32) {
    let dx = (w - cw).max(0.0) * 0.5;
    let dy = (h - ch).max(0.0) * 0.5;
    (x.clamp(-dx, dx), y.clamp(-dy, dy))
}

impl Layout {
    /// Returns the canvas center in logical pixels, independent of the image pan.
    pub fn center(self) -> (f32, f32) {
        (self.canvas.0 * 0.5, self.canvas.1 * 0.5)
    }

    /// Anchors a zoom at a canvas point until an image edge reaches the viewport.
    pub fn zoom_at(self, zoom: f32, (x, y): (f32, f32)) -> Viewport {
        let zoom = zoom.clamp(self.fit.min(0.05), 16.0);
        let factor = zoom / self.zoom;
        let anchor = (x - self.canvas.0 * 0.5, y - self.canvas.1 * 0.5);
        let offset = (
            anchor.0 + (self.offset.0 - anchor.0) * factor,
            anchor.1 + (self.offset.1 - anchor.1) * factor,
        );
        Viewport {
            zoom: Some(zoom),
            offset: clamp_offset(
                offset,
                self.canvas,
                (self.bounds.2 * factor, self.bounds.3 * factor),
            ),
        }
    }

    /// Moves oversized axes without exposing an empty strip beyond the image.
    pub fn pan(self, dx: f32, dy: f32) -> Viewport {
        let offset = (self.offset.0 + dx, self.offset.1 + dy);
        Viewport {
            zoom: Some(self.zoom),
            offset: clamp_offset(offset, self.canvas, (self.bounds.2, self.bounds.3)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_and_actual_size_respect_display_pixels() {
        let image = PixelSize::new(2400, 1200).unwrap();
        let fit = Viewport::default();
        assert!(fit.layout(image, (0., 600.), 1.).is_none());
        let layout = fit.layout(image, (800., 600.), 1.5).unwrap();
        assert_eq!(layout.bounds, (0., 100., 800., 400.));
        assert_eq!(layout.zoom, 0.5);
        let actual = layout.zoom_at(1., (400., 300.));
        assert_eq!(
            actual.layout(image, (800., 600.), 1.5).unwrap().bounds,
            (-400., -100., 1600., 800.)
        );
    }

    #[test]
    fn zoom_keeps_the_anchor_and_pan_stops_at_edges() {
        let image = PixelSize::new(800, 600).unwrap();
        let layout = |v: Viewport| v.layout(image, (800., 600.), 1.).unwrap();
        let zoomed = layout(layout(Viewport::default()).zoom_at(2., (100., 400.)));
        assert_eq!(zoomed.bounds, (-100., -400., 1600., 1200.));
        assert_eq!(
            layout(zoomed.pan(999., -999.)).bounds,
            (0., -600., 1600., 1200.)
        );
        assert_eq!(layout(zoomed.zoom_at(100., (0., 0.))).zoom, 16.);
    }
}
