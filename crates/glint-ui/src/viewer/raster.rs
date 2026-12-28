//! One display raster per photo. All edits and exports keep using the original pixels.
use super::*;
use glint_core::image::PixelSize;

/// Shared source and physical destination for a settled downscale.
pub struct Resize {
    pub source: Arc<RgbaImage>,
    pub size: PixelSize,
}

#[derive(Default)]
pub(super) struct Raster {
    pub(super) pixels: Option<RgbaImage>,
    requested: Option<PixelSize>,
    pending: bool,
}

impl Raster {
    pub(super) fn schedule(&mut self, ui: &mut Ui<'_>, target: PixelSize, source: PixelSize) {
        if !downscaled(target, source)
            || self.requested == Some(target)
            || source.width.get().max(source.height.get()) > 65_536
        {
            return;
        }
        self.requested = Some(target);
        self.pending = self.pixels.as_ref().is_none_or(|p| p.size() != target);
        if self.pending {
            ui.waker().wake();
        }
    }
}

pub(super) fn downscaled(target: PixelSize, source: PixelSize) -> bool {
    target.width < source.width || target.height < source.height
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
    /// Takes a new destination once, after the zoom has settled.
    pub fn take_resize(&mut self) -> Option<Resize> {
        let photo = self.photo.as_mut()?;
        if self.loading || !std::mem::take(&mut photo.raster.pending) {
            return None;
        }
        Some(Resize {
            source: photo.image.clone(),
            size: photo.raster.requested?,
        })
    }

    /// Discards stale completions, including same-sized frames from another photo.
    pub fn finish_resize(&mut self, source: &Arc<RgbaImage>, image: RgbaImage) {
        if let Some(photo) = &mut self.photo
            && Arc::ptr_eq(source, &photo.image)
            && photo.raster.requested == Some(image.size())
        {
            photo.raster.pixels = Some(image);
            self.revision = self.revision.wrapping_add(1);
        }
    }
}
