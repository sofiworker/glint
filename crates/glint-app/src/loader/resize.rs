//! Filter display pixels on the blocking worker, never inside a CPUI paint callback.
use glint_core::image::RgbaImage;
use glint_ui::Resize;
use std::{io, sync::Arc};

pub(crate) type Filtered = (Arc<RgbaImage>, RgbaImage);

pub(crate) fn filter(job: Resize, cancelled: &dyn Fn() -> bool) -> io::Result<Filtered> {
    let size = job.source.size();
    let (w, h) = (size.width.get(), size.height.get());
    let (tw, th) = (job.size.width.get(), job.size.height.get());
    if tw > w || th > h || w.max(h) > 65_536 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if cancelled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let pixels = cpui_render::scale_rgba(job.source.pixels(), w, (0, 0, w, h), (tw, th));
    Ok((job.source, RgbaImage::from_pixels(job.size, pixels)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use glint_core::image::PixelSize;

    #[test]
    fn resolves_stripes_and_preserves_transparent_edges() {
        let image = RgbaImage::from_pixels(
            PixelSize::new(4, 1).unwrap(),
            vec![
                0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 255, 255, 255, 0, 0, 0,
            ],
        )
        .unwrap();
        let job = Resize {
            source: image.into(),
            size: PixelSize::new(2, 1).unwrap(),
        };
        let (source, raster) = filter(job, &|| false).unwrap();
        assert_eq!(raster.pixels(), &[128, 128, 128, 255, 0, 0, 255, 128]);
        assert_eq!(source.size().width.get(), 4);
    }
}
