//! Filter display pixels on the blocking worker, never inside a CPUI paint callback.
use glint_media::PixelFrame;
use glint_ui::Resize;
use std::io;

pub(crate) type Filtered = (Resize, PixelFrame);

pub(crate) fn filter(job: Resize, cancelled: &dyn Fn() -> bool) -> io::Result<Filtered> {
    let size = job.source.size();
    let (w, h) = (size.width.get(), size.height.get());
    let (tw, th) = (job.size.width.get(), job.size.height.get());
    if tw > w || th > h {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if cancelled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let raster = if let Some(pixels) = job.source.rgba8()
        && w.max(h) <= 65_536
        && job.region.size == job.size
        && job.region.x == 0
        && job.region.y == 0
    {
        let pixels = cpui_render::scale_rgba(pixels, w, (0, 0, w, h), (tw, th));
        PixelFrame::from_pixels(job.size, pixels)?
    } else {
        job.source.display_region(job.size, job.region, cancelled)?
    };
    Ok((job, raster))
}

#[cfg(test)]
mod tests {
    use super::*;
    use glint_core::image::PixelSize;

    #[test]
    fn resolves_stripes_and_preserves_transparent_edges() {
        let image = PixelFrame::from_pixels(
            PixelSize::new(4, 1).unwrap(),
            vec![
                0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 255, 255, 255, 0, 0, 0,
            ],
        )
        .unwrap();
        let job = Resize {
            source: image.into(),
            size: PixelSize::new(2, 1).unwrap(),
            region: glint_core::image::CropRect {
                x: 0,
                y: 0,
                size: PixelSize::new(2, 1).unwrap(),
            },
        };
        let (job, raster) = filter(job, &|| false).unwrap();
        assert_eq!(raster.pixels(), &[128, 128, 128, 255, 0, 0, 255, 128]);
        assert_eq!(job.source.size().width.get(), 4);
    }
}
