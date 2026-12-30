//! SDL software blits into a CPU view. No video subsystem or window is needed.

use glint_core::image::{CropRect, PixelSize};
use glint_media::PixelFrame;
use sdl3::{
    pixels::{Color, Palette, PixelFormat},
    surface::Surface,
};
use std::io;

// Bound the mutable input copy even for an unusually wide, one-row image.
const STRIP_BYTES: usize = 256 * 1024;

/// Draws a native-resolution Gray8 or RGB8 region into a straight RGBA8 view.
/// All SDL surfaces are local to the calling worker. The shared source stays immutable.
///
/// # Errors
/// Rejects invalid bounds, other layouts, rows over 256 KiB, cancellation,
/// allocation and SDL failures.
pub fn blit_opaque(
    source: &PixelFrame,
    region: CropRect,
    cancelled: &dyn Fn() -> bool,
) -> io::Result<PixelFrame> {
    let (bytes, layout) = if let Some(gray) = source.gray8() {
        (gray, Layout::Gray)
    } else if let Some(rgb) = source.rgb8() {
        (rgb, Layout::Rgb)
    } else {
        return Err(io::ErrorKind::Unsupported.into());
    };
    let size = source.size();
    if !region.fits_within(size) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // PixelFrame already limits the entire packed allocation to 256 MiB.
    let stride = size.width.get() as usize * layout.channels();
    let offset = region.y as usize * stride + region.x as usize * layout.channels();
    layout.blit(&bytes[offset..], stride, region.size, cancelled)
}

#[derive(Clone, Copy)]
enum Layout {
    Gray,
    Rgb,
}

impl Layout {
    fn channels(self) -> usize {
        match self {
            Self::Gray => 1,
            Self::Rgb => 3,
        }
    }

    fn blit(
        self,
        bytes: &[u8],
        stride: usize,
        size: PixelSize,
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<PixelFrame> {
        let width = size.width.get() as usize;
        let height = size.height.get() as usize;
        let row = width
            .checked_mul(self.channels())
            .ok_or(io::ErrorKind::InvalidInput)?;
        let end = (height - 1)
            .checked_mul(stride)
            .and_then(|n| n.checked_add(row))
            .ok_or(io::ErrorKind::InvalidInput)?;
        if stride < row || end > bytes.len() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if row > STRIP_BYTES {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let mut view = PixelFrame::allocate(size)?;
        let (format, palette) = match self {
            Self::Gray => {
                let colors: [Color; 256] =
                    std::array::from_fn(|i| Color::RGB(i as u8, i as u8, i as u8));
                (
                    PixelFormat::INDEX8,
                    Some(Palette::with_colors(&colors).map_err(io::Error::other)?),
                )
            }
            Self::Rgb => (PixelFormat::RGB24, None),
        };

        // SDL's safe surface constructor takes a mutable slice even for a blit source.
        // Copy only a strip at a time and check cancellation between strips.
        let rows = (STRIP_BYTES / row).min(height);
        let mut strip = Vec::new();
        strip
            .try_reserve_exact(rows * row)
            .map_err(io::Error::other)?;
        let mut source = bytes[..end].chunks(stride);
        for target in view.pixels_mut().chunks_mut(rows * width * 4) {
            if cancelled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let lines = target.len() / (width * 4);
            strip.clear();
            for _ in 0..lines {
                let line = source.next().ok_or(io::ErrorKind::InvalidInput)?;
                strip.extend_from_slice(&line[..row]);
            }
            // Both surfaces cover complete rows with no padding. The validated RGBA8
            // allocation bounds all dimensions, pitches and lengths below i32::MAX.
            let mut input =
                Surface::from_data(&mut strip, width as u32, lines as u32, row as u32, format)
                    .map_err(io::Error::other)?;
            if let Some(palette) = &palette {
                input.set_palette(palette).map_err(io::Error::other)?;
            }
            let mut output = Surface::from_data(
                target,
                width as u32,
                lines as u32,
                (width * 4) as u32,
                PixelFormat::RGBA32,
            )
            .map_err(io::Error::other)?;
            input
                .blit(None, &mut output, None)
                .map_err(io::Error::other)?;
        }
        Ok(view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_every_gray_and_padded_rgb_without_reading_past_the_last_row() {
        let gray: Vec<u8> = (0..=255).collect();
        let ramp = Layout::Gray
            .blit(&gray, 16, PixelSize::new(16, 16).unwrap(), &|| false)
            .unwrap();
        for (pixel, g) in ramp.pixels().as_chunks::<4>().0.iter().zip(gray) {
            assert_eq!(*pixel, [g, g, g, 255]);
        }
        let rgb = [1, 2, 3, 4, 5, 6, 99, 99, 7, 8, 9, 10, 11, 12];
        let size = PixelSize::new(2, 2).unwrap();
        let out = Layout::Rgb.blit(&rgb, 8, size, &|| false).unwrap();
        assert_eq!(
            out.pixels(),
            [1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255]
        );
        for (bytes, stride) in [(&rgb[..13], 8), (&rgb[..], 5), (&rgb[..], usize::MAX)] {
            assert_eq!(
                Layout::Rgb
                    .blit(bytes, stride, size, &|| false)
                    .err()
                    .unwrap()
                    .kind(),
                io::ErrorKind::InvalidInput
            );
        }
    }

    #[test]
    fn rejects_a_row_larger_than_the_scratch_budget_before_allocating_a_view() {
        let width = STRIP_BYTES + 1;
        let size = PixelSize::new(width as u32, 1).unwrap();
        let result = Layout::Gray.blit(&vec![0; width], width, size, &|| false);
        assert_eq!(result.err().unwrap().kind(), io::ErrorKind::Unsupported);
    }

    #[test]
    fn odd_width_rgb_spans_multiple_strips_and_can_be_cancelled() {
        use std::cell::Cell;
        let size = PixelSize::new(801, 327).unwrap();
        let bytes: Vec<u8> = (0..801 * 327 * 3).map(|v| v as u8).collect();
        let view = Layout::Rgb.blit(&bytes, 801 * 3, size, &|| false).unwrap();
        for (rgb, rgba) in bytes
            .as_chunks::<3>()
            .0
            .iter()
            .zip(view.pixels().as_chunks::<4>().0)
        {
            assert_eq!(*rgba, [rgb[0], rgb[1], rgb[2], 255]);
        }
        let checks = Cell::new(0);
        let error = Layout::Rgb
            .blit(&bytes, 801 * 3, size, &|| {
                checks.set(checks.get() + 1);
                checks.get() == 3
            })
            .err()
            .unwrap();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    }
}
