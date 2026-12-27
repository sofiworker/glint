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
    pub(super) fn schedule(&mut self, ui: &mut Ui<'_>, layout: Layout, source: PixelSize) {
        let target = physical_size(layout, ui.scale_factor());
        if target == source
            || layout.zoom >= 1.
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

// Snap the origin and size separately. Rounding both edges independently can
// add a pixel during panning and force a second nearest-neighbor resample.
pub(super) fn physical_size(layout: Layout, scale: f32) -> PixelSize {
    let (_, _, w, h) = layout.bounds;
    PixelSize::new(
        (w * scale).round().max(1.) as u32,
        (h * scale).round().max(1.) as u32,
    )
    .expect("each displayed axis covers at least one pixel")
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
