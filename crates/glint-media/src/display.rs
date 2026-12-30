//! Prepare display pixels directly at the requested resolution.

use crate::PixelFrame;
use glint_core::image::{CropRect, PixelSize};
use image::ColorType;
use std::io;

impl PixelFrame {
    /// Builds a straight-alpha RGBA8 raster for display or clipboard use.
    /// Downsampling averages premultiplied color before reducing precision.
    ///
    /// # Errors
    /// Rejects enlargement, cancellation and allocation failures.
    pub fn display(&self, size: PixelSize, cancelled: &dyn Fn() -> bool) -> io::Result<Self> {
        self.display_region(size, CropRect { x: 0, y: 0, size }, cancelled)
    }

    /// Renders a window of a virtual display raster without allocating the full raster.
    /// Region coordinates refer to the downsampled grid, so panning preserves sample weights.
    ///
    /// # Errors
    /// Rejects enlargement, out-of-bounds regions, cancellation and allocation failures.
    pub fn display_region(
        &self,
        grid: PixelSize,
        region: CropRect,
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<Self> {
        if grid.width > self.size().width
            || grid.height > self.size().height
            || !region.fits_within(grid)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let mut out = PixelFrame::allocate(region.size)?;
        let window = (grid, region.x, region.y);
        let word = |p: &[u8]| u64::from(u16::from_ne_bytes([p[0], p[1]]));
        let byte = |v| u64::from(v) * 257;
        match self.color {
            ColorType::L8 => self.render(&mut out, window, cancelled, |p| {
                [byte(p[0]), byte(p[0]), byte(p[0]), 65535]
            }),
            ColorType::La8 => self.render(&mut out, window, cancelled, |p| {
                [byte(p[0]), byte(p[0]), byte(p[0]), byte(p[1])]
            }),
            ColorType::Rgb8 => self.render(&mut out, window, cancelled, |p| {
                [byte(p[0]), byte(p[1]), byte(p[2]), 65535]
            }),
            ColorType::Rgba8 => self.render(&mut out, window, cancelled, |p| {
                [byte(p[0]), byte(p[1]), byte(p[2]), byte(p[3])]
            }),
            ColorType::L16 => self.render(&mut out, window, cancelled, |p| {
                [word(p), word(p), word(p), 65535]
            }),
            ColorType::La16 => self.render(&mut out, window, cancelled, |p| {
                [word(p), word(p), word(p), word(&p[2..])]
            }),
            ColorType::Rgb16 => self.render(&mut out, window, cancelled, |p| {
                [word(p), word(&p[2..]), word(&p[4..]), 65535]
            }),
            ColorType::Rgba16 => self.render(&mut out, window, cancelled, |p| {
                [word(p), word(&p[2..]), word(&p[4..]), word(&p[6..])]
            }),
            _ => unreachable!("only integer layouts enter the frame"),
        }?;
        Ok(out)
    }

    fn render(
        &self,
        output: &mut PixelFrame,
        (grid, x0, y0): (PixelSize, u32, u32),
        cancelled: &dyn Fn() -> bool,
        sample: impl Fn(&[u8]) -> [u64; 4],
    ) -> io::Result<()> {
        let w = u64::from(self.size().width.get());
        let h = u64::from(self.size().height.get());
        let tw = u64::from(grid.width.get());
        let th = u64::from(grid.height.get());
        let stride = output.size().width.get() as usize * 4;
        let bpp = usize::from(self.color.bytes_per_pixel());
        let bytes = self.pixels();
        for (y, row) in output.pixels_mut().chunks_exact_mut(stride).enumerate() {
            if cancelled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            if (w, h) == (tw, th) {
                let offset = ((y + y0 as usize) * w as usize + x0 as usize) * bpp;
                for (dst, src) in row
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(bytes[offset..].chunks_exact(bpp))
                {
                    *dst = sample(src).map(|v| ((v + 128) / 257) as u8);
                }
                continue;
            }
            // Integer overlaps cover exactly w*h units per destination pixel.
            // Even 65535² * MAX_PIXELS fits u64. No full-size RGBA intermediate.
            let top = (y as u64 + u64::from(y0)) * h;
            let bottom = top + h;
            for (x, dst) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let left = (x as u64 + u64::from(x0)) * w;
                let right = left + w;
                let mut sum = [0u64; 4];
                for sy in top / th..bottom.div_ceil(th) {
                    let dy = bottom.min((sy + 1) * th) - top.max(sy * th);
                    for sx in left / tw..right.div_ceil(tw) {
                        let dx = right.min((sx + 1) * tw) - left.max(sx * tw);
                        let [r, g, b, a] = sample(&bytes[(sy * w + sx) as usize * bpp..]);
                        let weight = dx * dy * a;
                        sum[0] += r * weight;
                        sum[1] += g * weight;
                        sum[2] += b * weight;
                        sum[3] += weight;
                    }
                }
                if sum[3] != 0 {
                    let color = sum[3] * 257;
                    let area = w * h * 257;
                    for i in 0..3 {
                        dst[i] = ((sum[i] + color / 2) / color) as u8;
                    }
                    dst[3] = ((sum[3] + area / 2) / area) as u8;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gray16_display_rounds_and_never_changes_the_source() {
        let pixels: Vec<_> = [0u16, 255, 32768, 65535]
            .into_iter()
            .flat_map(u16::to_ne_bytes)
            .collect();
        let source = PixelFrame::packed(
            PixelSize::new(4, 1).unwrap(),
            ColorType::L16,
            pixels.clone(),
        )
        .unwrap();
        let display = source.display(source.size(), &|| false).unwrap();
        assert_eq!(
            display.pixels(),
            [
                0, 0, 0, 255, 1, 1, 1, 255, 128, 128, 128, 255, 255, 255, 255, 255
            ]
        );
        assert_eq!(source.pixels(), pixels);
        assert!(source.rgba8().is_none());
        assert!(
            source
                .display(PixelSize::new(5, 1).unwrap(), &|| false)
                .is_err()
        );
        assert!(source.display(source.size(), &|| true).is_err());
    }

    #[test]
    fn weighted_alpha_excludes_hidden_color_and_handles_fractional_columns() {
        let pixels = [65535u16, 0, 0, 65535, 65535, 65535]
            .into_iter()
            .flat_map(u16::to_ne_bytes)
            .collect();
        let source =
            PixelFrame::packed(PixelSize::new(3, 1).unwrap(), ColorType::La16, pixels).unwrap();
        let display = source
            .display(PixelSize::new(2, 1).unwrap(), &|| false)
            .unwrap();
        assert_eq!(display.pixels(), [0, 0, 0, 85, 170, 170, 170, 255]);
    }

    #[test]
    fn window_matches_the_same_pixels_of_a_full_render() {
        let pixels = (0..35u8).flat_map(|v| [v, v * 3, v * 7]).collect();
        let source =
            PixelFrame::packed(PixelSize::new(7, 5).unwrap(), ColorType::Rgb8, pixels).unwrap();
        for grid in [source.size(), PixelSize::new(5, 3).unwrap()] {
            let region = CropRect {
                x: 2,
                y: 1,
                size: PixelSize::new(3, 2).unwrap(),
            };
            let full = source.display(grid, &|| false).unwrap();
            let window = source.display_region(grid, region, &|| false).unwrap();
            assert_eq!(window.pixels(), full.cropped(region).unwrap().pixels());
            assert!(
                source
                    .display_region(
                        grid,
                        CropRect {
                            x: u32::MAX,
                            ..region
                        },
                        &|| false
                    )
                    .is_err()
            );
        }
    }

    #[test]
    fn byte_budget_is_independent_of_pixel_budget() {
        let size = PixelSize::new(8192, 8192).unwrap();
        assert_eq!(
            PixelFrame::byte_len(size, ColorType::L8).unwrap(),
            64 * 1024 * 1024
        );
        assert_eq!(
            PixelFrame::byte_len(size, ColorType::Rgba16)
                .unwrap_err()
                .kind(),
            io::ErrorKind::FileTooLarge
        );
    }
}
