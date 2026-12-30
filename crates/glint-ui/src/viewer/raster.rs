//! Keep a fitted image for interaction and a bounded detail window for zoomed views.
use super::*;

/// Shared source and physical destination for a display conversion.
pub struct Resize {
    pub source: Arc<PixelFrame>,
    /// Virtual dimensions of the complete raster, capped at source resolution.
    pub size: PixelSize,
    /// Rectangle to render in that grid. Only this region needs storage.
    pub region: CropRect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Window {
    grid: PixelSize,
    region: CropRect,
}

impl Window {
    fn full(grid: PixelSize) -> Self {
        Self {
            grid,
            region: CropRect {
                x: 0,
                y: 0,
                size: grid,
            },
        }
    }

    fn visible(grid: PixelSize, image: Rect, canvas: Rect) -> Self {
        fn axis(length: u32, origin: f32, extent: f32, start: f32, span: f32) -> (u32, u32) {
            let scale = f64::from(length) / f64::from(extent);
            let left = (f64::from(start - origin) * scale).floor() as u32;
            let right = (f64::from(start + span - origin) * scale).ceil() as u32;
            let left = left.min(length - 1);
            (left, right.clamp(left + 1, length) - left)
        }
        let (x, w) = axis(grid.width.get(), image.x, image.w, canvas.x, canvas.w);
        let (y, h) = axis(grid.height.get(), image.y, image.h, canvas.y, canvas.h);
        let size = PixelSize::new(w, h).expect("the clamped viewport contains at least one pixel");
        Self {
            grid,
            region: CropRect { x, y, size },
        }
    }

    // Keep a margin for short pans without scheduling another worker job.
    fn padded(self) -> Self {
        fn axis(length: u32, start: u32, span: u32) -> (u32, u32) {
            let left = start.saturating_sub(span / 4);
            let right = (start + span + span / 4).min(length);
            (left, right - left)
        }
        let CropRect { x, y, size } = self.region;
        let (x, w) = axis(self.grid.width.get(), x, size.width.get());
        let (y, h) = axis(self.grid.height.get(), y, size.height.get());
        let size = PixelSize::new(w, h).expect("padding preserves a nonempty rectangle");
        Self {
            grid: self.grid,
            region: CropRect { x, y, size },
        }
    }

    fn covers(self, other: Self) -> bool {
        let a = self.region;
        let b = other.region;
        self.grid == other.grid
            && a.x <= b.x
            && a.y <= b.y
            && a.x + a.size.width.get() >= b.x + b.size.width.get()
            && a.y + a.size.height.get() >= b.y + b.size.height.get()
    }

    fn placement(self, image: Rect) -> Rect {
        let sx = image.w / self.grid.width.get() as f32;
        let sy = image.h / self.grid.height.get() as f32;
        let CropRect { x, y, size } = self.region;
        Rect::new(
            image.x + x as f32 * sx,
            image.y + y as f32 * sy,
            size.width.get() as f32 * sx,
            size.height.get() as f32 * sy,
        )
    }
}

#[derive(Default)]
pub(super) struct Raster {
    pub(super) pixels: Option<PixelFrame>,
    detail: Option<(Window, PixelFrame)>,
    requested: Option<Window>,
    pending: bool,
}

fn grid(target: PixelSize, source: PixelSize) -> PixelSize {
    PixelSize {
        width: target.width.min(source.width),
        height: target.height.min(source.height),
    }
}

impl Raster {
    pub(super) fn cancel_request(&mut self) {
        self.requested = None;
        self.pending = false;
    }

    pub(super) fn schedule(
        &mut self,
        ui: &mut Ui<'_>,
        target: PixelSize,
        source: &PixelFrame,
        image: Rect,
        canvas: Rect,
        prepare_native: bool,
    ) {
        let grid = grid(target, source.size());
        let visible = if source.rgba8().is_some() && !prepare_native {
            if grid == source.size() {
                self.cancel_request();
                return;
            }
            Window::full(grid)
        } else {
            Window::visible(grid, image, canvas)
        };
        if self.requested.is_some_and(|w| w.covers(visible)) {
            return;
        }
        let window = visible.padded();
        self.requested = Some(window);
        self.pending = if window.region.size == grid {
            self.detail = None;
            self.pixels.as_ref().is_none_or(|p| p.size() != grid)
        } else {
            if let Some((cached, _)) = &self.detail
                && cached.covers(visible)
            {
                self.requested = Some(*cached);
                self.pending = false;
                return;
            }
            true
        };
        if self.pending {
            ui.waker().wake();
        }
    }

    fn visible_detail(
        &self,
        target: PixelSize,
        source: PixelSize,
        image: Rect,
        canvas: Rect,
    ) -> Option<(Rect, &PixelFrame)> {
        let (window, pixels) = self.detail.as_ref()?;
        let visible = Window::visible(grid(target, source), image, canvas);
        window
            .covers(visible)
            .then(|| (window.placement(image), pixels))
    }
}

/// Borrow display pixels for one paint. Crop marks and controls stay in CPUI.
pub(super) struct PreparedView<'a> {
    destination: Rect,
    size: PixelSize,
    rgba: &'a [u8],
}

impl Photo {
    pub(super) fn prepared_view(
        &self,
        target: PixelSize,
        image: Rect,
        canvas: Rect,
    ) -> Option<PreparedView<'_>> {
        let detail = self
            .raster
            .visible_detail(target, self.source_size, image, canvas);
        let (destination, pixels) = detail.unwrap_or_else(|| {
            // Reuse a filtered overview during nearby zoom steps and resizes.
            let smaller =
                target.width < self.source_size.width || target.height < self.source_size.height;
            let overview = self.raster.pixels.as_ref().filter(|r| {
                r.size() == self.source_size
                    || self.image.rgba8().is_none()
                    || (smaller
                        && target.width.get() <= r.size().width.get().saturating_mul(2)
                        && target.height.get() <= r.size().height.get().saturating_mul(2))
            });
            (image, overview.unwrap_or(&self.image))
        });
        Some(PreparedView {
            destination,
            size: pixels.size(),
            rgba: pixels.rgba8()?,
        })
    }
}

impl PreparedView<'_> {
    pub(super) fn paint(&self, frame: &mut Frame<'_>, clip: Rect, opacity: f32) {
        frame.with_opacity(opacity, |frame| {
            frame.pixels_scaled(
                self.destination,
                self.size.width.get(),
                self.size.height.get(),
                self.rgba,
                clip,
            );
        });
    }
}

// Snap the origin and size separately. Rounding both edges independently can
// add a pixel during panning and force a second nearest-neighbor resample.
pub(super) fn placement(canvas: Rect, bounds: (f32, f32, f32, f32), dpi: f32) -> (Rect, PixelSize) {
    let (x, y, w, h) = bounds;
    let extent = PixelSize::new(
        (w * dpi).round().max(1.) as u32,
        (h * dpi).round().max(1.) as u32,
    )
    .expect("each displayed axis covers at least one pixel");
    let image = Rect::new(
        ((canvas.x + x) * dpi).round() / dpi,
        ((canvas.y + y) * dpi).round() / dpi,
        extent.width.get() as f32 / dpi,
        extent.height.get() as f32 / dpi,
    );
    (image, extent)
}

impl Viewer {
    /// Requests bounded display views even when the source is already drawable
    /// RGBA8. The host enables this before layout while a presenter is active.
    /// Without a presenter, native-size RGBA8 can be painted from the source.
    pub fn set_native_view_required(&mut self, required: bool) {
        self.prepare_native = required;
    }

    /// Takes a new destination once, after the zoom has settled.
    pub fn take_resize(&mut self) -> Option<Resize> {
        let photo = self.photo.as_mut()?;
        if self.loading || !std::mem::take(&mut photo.raster.pending) {
            return None;
        }
        let window = photo.raster.requested?;
        Some(Resize {
            source: photo.image.clone(),
            size: window.grid,
            region: window.region,
        })
    }

    /// Reports whether a prepared frame still belongs to the current view.
    ///
    /// The application must perform this check before handing the frame to a
    /// native presenter. A late frame must not become visible even when the
    /// CPUI painter would discard it below.
    #[must_use]
    pub fn resize_is_current(&self, job: &Resize, image: &PixelFrame) -> bool {
        let window = Window {
            grid: job.size,
            region: job.region,
        };
        !self.loading
            && self.photo.as_ref().is_some_and(|photo| {
                Arc::ptr_eq(&job.source, &photo.image)
                    && image.rgba8().is_some()
                    && image.size() == job.region.size
                    && photo.raster.requested == Some(window)
            })
    }

    /// Installs a prepared frame when it still belongs to the current view.
    ///
    /// Returns `false` for a stale completion, including a same-sized region
    /// from a previous pan.
    pub fn finish_resize(&mut self, job: &Resize, image: PixelFrame) -> bool {
        if self.resize_is_current(job, &image)
            && let Some(photo) = &mut self.photo
        {
            if image.size() == job.size {
                photo.raster.pixels = Some(image);
            } else {
                let window = Window {
                    grid: job.size,
                    region: job.region,
                };
                photo.raster.detail = Some((window, image));
            }
            self.revision = self.revision.wrapping_add(1);
            return true;
        }
        false
    }
}
