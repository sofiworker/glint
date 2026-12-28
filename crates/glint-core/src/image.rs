//! Source pixel dimensions for screenshots, images, and video frames, independent of UI scaling.

use std::num::NonZeroU32;

/// Pixel dimensions with nonzero width and height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelSize {
    pub width: NonZeroU32,
    pub height: NonZeroU32,
}

impl PixelSize {
    /// Returns `None` if either dimension is zero.
    ///
    /// ```
    /// use glint_core::image::PixelSize;
    ///
    /// let size = PixelSize::new(1920, 1080).expect("both dimensions are nonzero");
    /// assert_eq!(size.width.get(), 1920);
    /// assert!(PixelSize::new(0, 1080).is_none());
    /// ```
    #[must_use]
    pub fn new(width: u32, height: u32) -> Option<Self> {
        Some(Self {
            width: NonZeroU32::new(width)?,
            height: NonZeroU32::new(height)?,
        })
    }
}

/// A nonempty region in source pixels, measured from the top left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub size: PixelSize,
}

/// Source container identified by the decoder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Bmp,
}

/// Horizontal swaps left and right. Vertical swaps top and bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flip {
    Horizontal,
    Vertical,
}

/// A lossless 90-degree rotation in screen coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuarterTurn {
    Left,
    Right,
}

/// One packed, straight-alpha RGBA8 image. The storage moves from decoder to viewer.
pub struct RgbaImage {
    size: PixelSize,
    pixels: Vec<u8>,
    opaque: Option<bool>,
}

impl RgbaImage {
    /// Maximum number of RGBA8 pixels per decoded image (256 MiB).
    pub const MAX_PIXELS: usize = 64 * 1024 * 1024;

    fn byte_len(size: PixelSize) -> std::io::Result<usize> {
        (size.width.get() as usize)
            .checked_mul(size.height.get() as usize)
            .filter(|&n| n <= Self::MAX_PIXELS)
            .map(|n| n * 4)
            .ok_or_else(|| std::io::ErrorKind::FileTooLarge.into())
    }

    /// Takes ownership of tightly packed, top-down RGBA8 pixels.
    ///
    /// # Errors
    /// Rejects oversized frames and buffers that do not match the dimensions.
    pub fn from_pixels(size: PixelSize, pixels: Vec<u8>) -> std::io::Result<Self> {
        if Self::byte_len(size)? != pixels.len() {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        Ok(Self {
            size,
            pixels,
            opaque: None,
        })
    }

    /// Allocates a zeroed image with a 256 MiB limit per decoded frame.
    ///
    /// # Errors
    /// Returns an error for excessive dimensions, arithmetic overflow or allocation failure.
    pub fn allocate(size: PixelSize) -> std::io::Result<Self> {
        let len = Self::byte_len(size)?;
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(len)
            .map_err(std::io::Error::other)?;
        pixels.resize(len, 0);
        Self::from_pixels(size, pixels)
    }

    /// Copies a region without resampling or changing the original.
    ///
    /// # Errors
    /// Rejects regions outside the source and reports allocation failures.
    pub fn cropped(&self, region: CropRect) -> std::io::Result<Self> {
        let CropRect { x, y, size } = region;
        if size.width.get() > self.size.width.get().saturating_sub(x)
            || size.height.get() > self.size.height.get().saturating_sub(y)
        {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        let mut out = Self::allocate(size)?;
        let stride = self.size.width.get() as usize * 4;
        let start = x as usize * 4;
        let width = size.width.get() as usize * 4;
        let rows = self.pixels.chunks_exact(stride).skip(y as usize);
        for (src, dst) in rows.zip(out.pixels.chunks_exact_mut(width)) {
            dst.copy_from_slice(&src[start..start + width]);
        }
        if self.is_known_opaque() {
            out.opaque = Some(true);
        } else {
            out.refresh_opacity();
        }
        Ok(out)
    }

    /// Rotates all pixels, including alpha, without changing the original.
    ///
    /// # Errors
    /// Returns an error if the destination buffer cannot be allocated.
    pub fn rotated(&self, turn: QuarterTurn) -> std::io::Result<Self> {
        let PixelSize { width, height } = self.size;
        let mut out = Self::allocate(PixelSize {
            width: height,
            height: width,
        })?;
        let (w, h) = (width.get() as usize, height.get() as usize);
        let (src, _) = self.pixels.as_chunks::<4>();
        let (dst, _) = out.pixels.as_chunks_mut::<4>();
        // Work in short strips to keep adjacent output columns in cache on large frames.
        const STRIP: usize = 32;
        for start in (0..w).step_by(STRIP) {
            for y in 0..h {
                for x in start..w.min(start + STRIP) {
                    let index = match turn {
                        QuarterTurn::Right => x * h + (h - 1 - y),
                        QuarterTurn::Left => (w - 1 - x) * h + y,
                    };
                    dst[index] = src[y * w + x];
                }
            }
        }
        out.opaque = self.opaque;
        Ok(out)
    }

    /// Mirrors whole pixels into a new buffer, preserving the original and its alpha.
    ///
    /// # Errors
    /// Returns an error if the destination buffer cannot be allocated.
    pub fn flipped(&self, direction: Flip) -> std::io::Result<Self> {
        let mut out = Self::allocate(self.size)?;
        let stride = self.size.width.get() as usize * 4;
        let rows = self.pixels.chunks_exact(stride);
        let target = out.pixels.chunks_exact_mut(stride);
        match direction {
            Flip::Horizontal => {
                for (src, dst) in rows.zip(target) {
                    let pixels = src.as_chunks::<4>().0.iter().rev();
                    for (to, from) in dst.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
                        *to = *from;
                    }
                }
            }
            Flip::Vertical => {
                for (src, dst) in rows.rev().zip(target) {
                    dst.copy_from_slice(src);
                }
            }
        }
        out.opaque = self.opaque;
        Ok(out)
    }

    /// Returns the source dimensions after orientation correction.
    pub fn size(&self) -> PixelSize {
        self.size
    }

    /// Returns the packed pixels, starting at the top left.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Gives the decoder access to the exact frame buffer and invalidates the opacity hint.
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        self.opaque = None;
        &mut self.pixels
    }

    /// Scans the alpha channel once on the decoding worker to skip background painting.
    pub fn refresh_opacity(&mut self) {
        // Check 16 alpha bytes per branch while still exiting early on transparency.
        let (blocks, tail) = self.pixels.as_chunks::<64>();
        let opaque = blocks.iter().all(|block| {
            let words = block.as_chunks::<16>().0;
            let combined = u128::from_le_bytes(words[0])
                & u128::from_le_bytes(words[1])
                & u128::from_le_bytes(words[2])
                & u128::from_le_bytes(words[3]);
            const ALPHA: u128 = 0xff000000_ff000000_ff000000_ff000000;
            combined & ALPHA == ALPHA
        }) && tail.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255);
        self.opaque = Some(opaque);
    }

    /// Reports whether any pixel has alpha below 255, or `None` before a scan.
    pub fn has_transparency(&self) -> Option<bool> {
        self.opaque.map(|opaque| !opaque)
    }

    /// Returns true only when all pixels have been verified opaque since the last write.
    pub fn is_known_opaque(&self) -> bool {
        self.opaque == Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_copies_exact_rows_rechecks_alpha_and_rejects_outside_bounds() {
        let pixels: Vec<_> = (0..9)
            .flat_map(|n| [n, 7, 8, if n == 4 { 31 } else { 255 }])
            .collect();
        let mut image =
            RgbaImage::from_pixels(PixelSize::new(3, 3).unwrap(), pixels.clone()).unwrap();
        image.refresh_opacity();
        let region = CropRect {
            x: 1,
            y: 1,
            size: PixelSize::new(2, 2).unwrap(),
        };
        let crop = image.cropped(region).unwrap();
        assert_eq!(crop.size(), region.size);
        assert_eq!(crop.pixels(), [&pixels[16..24], &pixels[28..36]].concat());
        assert_eq!(crop.has_transparency(), Some(true));
        let corner = image
            .cropped(CropRect {
                x: 2,
                y: 2,
                size: PixelSize::new(1, 1).unwrap(),
            })
            .unwrap();
        assert_eq!(corner.pixels(), &pixels[32..]);
        assert!(corner.is_known_opaque());
        for (x, y) in [(2, 1), (1, 2), (u32::MAX, 0), (0, u32::MAX)] {
            assert_eq!(
                image
                    .cropped(CropRect { x, y, ..region })
                    .err()
                    .unwrap()
                    .kind(),
                std::io::ErrorKind::InvalidInput
            );
        }
        assert_eq!(image.pixels(), pixels);
    }

    #[test]
    fn flips_move_complete_pixels_and_are_their_own_inverse() {
        let pixels: Vec<_> = (1..=6).flat_map(|n| [n, 7, 8, 255 - n]).collect();
        let image = RgbaImage::from_pixels(PixelSize::new(3, 2).unwrap(), pixels.clone()).unwrap();
        for (direction, order) in [
            (Flip::Horizontal, [3, 2, 1, 6, 5, 4]),
            (Flip::Vertical, [4, 5, 6, 1, 2, 3]),
        ] {
            let flipped = image.flipped(direction).unwrap();
            assert_eq!(flipped.size(), image.size());
            let expected: Vec<_> = order.into_iter().flat_map(|n| [n, 7, 8, 255 - n]).collect();
            assert_eq!(flipped.pixels(), expected);
            assert_eq!(flipped.flipped(direction).unwrap().pixels(), pixels);
            assert_eq!(image.pixels(), pixels);
        }
    }

    #[test]
    fn alpha_scan_checks_every_lane_and_partial_block() {
        let mut image =
            RgbaImage::from_pixels(PixelSize::new(35, 1).unwrap(), [0, 1, 2, 255].repeat(35))
                .unwrap();
        image.refresh_opacity();
        assert!(image.flipped(Flip::Vertical).unwrap().is_known_opaque());
        for offset in (3..image.pixels().len()).step_by(4) {
            image.pixels_mut()[offset] = 127;
            image.refresh_opacity();
            assert!(!image.is_known_opaque());
            image.pixels_mut()[offset] = 255;
        }
    }

    #[test]
    fn rotations_keep_alpha_and_restore_the_original() {
        let size = PixelSize::new(3, 2).unwrap();
        assert!(RgbaImage::from_pixels(size, vec![0; 23]).is_err());
        let pixels = (1..=6).flat_map(|v| [v, 20, 30, 255 - v]).collect();
        let image = RgbaImage::from_pixels(size, pixels).unwrap();
        let right = image.rotated(QuarterTurn::Right).unwrap();
        assert_eq!(right.size(), PixelSize::new(2, 3).unwrap());
        assert_eq!(
            right
                .pixels()
                .iter()
                .step_by(4)
                .copied()
                .collect::<Vec<_>>(),
            [4, 1, 5, 2, 6, 3]
        );
        assert_eq!(
            right.rotated(QuarterTurn::Left).unwrap().pixels(),
            image.pixels()
        );
    }

    #[test]
    fn opacity_hint_expires_on_mutation() {
        let mut image = RgbaImage::allocate(PixelSize::new(2, 1).unwrap()).unwrap();
        image
            .pixels_mut()
            .copy_from_slice(&[0, 0, 0, 255, 0, 0, 0, 255]);
        image.refresh_opacity();
        assert!(image.is_known_opaque());
        image.pixels_mut()[7] = 254;
        assert_eq!(image.has_transparency(), None);
        assert!(!image.is_known_opaque());
        image.refresh_opacity();
        assert_eq!(image.has_transparency(), Some(true));
        assert!(!image.is_known_opaque());
    }

    #[test]
    fn bounds_frame_allocations() {
        for (w, h) in [(8193, 8192), (u32::MAX, 2), (1 << 30, 1)] {
            let size = PixelSize::new(w, h).unwrap();
            assert_eq!(
                RgbaImage::allocate(size).err().unwrap().kind(),
                std::io::ErrorKind::FileTooLarge
            );
        }
        assert_eq!(
            RgbaImage::allocate(PixelSize::new(3, 2).unwrap())
                .unwrap()
                .pixels()
                .len(),
            24
        );
    }

    #[test]
    fn rejects_empty_images() {
        assert!(PixelSize::new(0, 1).is_none());
        assert!(PixelSize::new(1, 0).is_none());
        assert!(PixelSize::new(1, 1).is_some());
    }
}
