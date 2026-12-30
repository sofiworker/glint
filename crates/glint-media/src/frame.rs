//! Packed integer samples in the layout supplied by the codec.

use glint_core::image::{CropRect, Flip, PixelSize, QuarterTurn};
use image::ColorType;
use std::io;

/// Packed sample layouts that the media presenter can inspect without decoding again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelLayout {
    /// One 8-bit luminance sample per pixel.
    Gray8,
    /// One 8-bit luminance sample and one 8-bit alpha sample per pixel.
    GrayA8,
    /// Three 8-bit red, green and blue samples per pixel.
    Rgb8,
    /// Four 8-bit red, green, blue and alpha samples per pixel.
    Rgba8,
    /// One 16-bit luminance sample per pixel.
    Gray16,
    /// One 16-bit luminance sample and one 16-bit alpha sample per pixel.
    GrayA16,
    /// Three 16-bit red, green and blue samples per pixel.
    Rgb16,
    /// Four 16-bit red, green, blue and alpha samples per pixel.
    Rgba16,
}

impl PixelLayout {
    fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Gray8 => 1,
            Self::GrayA8 | Self::Gray16 => 2,
            Self::Rgb8 => 3,
            Self::Rgba8 | Self::GrayA16 => 4,
            Self::Rgb16 => 6,
            Self::Rgba16 => 8,
        }
    }
}

/// A borrowed, tightly packed view of the decoded frame.
#[derive(Debug, Clone, Copy)]
pub struct FrameView<'a> {
    size: PixelSize,
    layout: PixelLayout,
    pixels: &'a [u8],
}

impl<'a> FrameView<'a> {
    /// Returns the frame dimensions in source pixels.
    #[must_use]
    pub fn size(self) -> PixelSize {
        self.size
    }

    /// Returns the packed sample layout.
    #[must_use]
    pub fn layout(self) -> PixelLayout {
        self.layout
    }

    /// Returns the packed, top-down sample bytes.
    #[must_use]
    pub fn pixels(self) -> &'a [u8] {
        self.pixels
    }

    /// Returns the byte stride of one packed row.
    #[must_use]
    pub fn stride(self) -> usize {
        self.size.width.get() as usize * self.layout.bytes_per_pixel()
    }
}

/// How the working samples should be interpreted when displayed as sRGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorStatus {
    /// No embedded profile was reported.
    AssumedSrgb,
    /// Converted from the embedded RGB profile at the decoded bit depth.
    ConvertedToSrgb,
    /// The embedded profile was unusable for this pixel layout.
    UnsupportedProfile,
}

/// A top-down, tightly packed frame with native-endian channels and straight alpha.
pub struct PixelFrame {
    size: PixelSize,
    pixels: Vec<u8>,
    pub(crate) color: ColorType,
    pub(crate) status: ColorStatus,
    opaque: Option<bool>,
}

impl PixelFrame {
    /// Pixel bound also applies to any derived RGBA8 display buffer.
    pub const MAX_PIXELS: usize = 64 * 1024 * 1024;

    pub(crate) const MAX_BYTES: usize = 256 * 1024 * 1024;

    pub(crate) fn byte_len(size: PixelSize, color: ColorType) -> io::Result<usize> {
        (size.width.get() as usize)
            .checked_mul(size.height.get() as usize)
            .filter(|&n| n <= Self::MAX_PIXELS)
            .and_then(|n| n.checked_mul(usize::from(color.bytes_per_pixel())))
            .filter(|&n| n <= Self::MAX_BYTES)
            .ok_or_else(|| io::ErrorKind::FileTooLarge.into())
    }

    /// Takes ownership of tightly packed, top-down RGBA8 pixels.
    ///
    /// # Errors
    /// Rejects oversized frames and buffers that do not match the dimensions.
    pub fn from_pixels(size: PixelSize, pixels: Vec<u8>) -> io::Result<Self> {
        Self::packed(size, ColorType::Rgba8, pixels)
    }

    /// Takes ownership of tightly packed samples in the declared layout.
    ///
    /// # Errors
    /// Rejects oversized frames and buffers whose length does not match the
    /// dimensions and layout.
    pub fn from_packed(size: PixelSize, layout: PixelLayout, pixels: Vec<u8>) -> io::Result<Self> {
        let color = match layout {
            PixelLayout::Gray8 => ColorType::L8,
            PixelLayout::GrayA8 => ColorType::La8,
            PixelLayout::Rgb8 => ColorType::Rgb8,
            PixelLayout::Rgba8 => ColorType::Rgba8,
            PixelLayout::Gray16 => ColorType::L16,
            PixelLayout::GrayA16 => ColorType::La16,
            PixelLayout::Rgb16 => ColorType::Rgb16,
            PixelLayout::Rgba16 => ColorType::Rgba16,
        };
        Self::packed(size, color, pixels)
    }

    pub(crate) fn packed(size: PixelSize, color: ColorType, pixels: Vec<u8>) -> io::Result<Self> {
        if Self::byte_len(size, color)? != pixels.len() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Self {
            size,
            pixels,
            color,
            status: ColorStatus::AssumedSrgb,
            opaque: None,
        })
    }

    /// Allocates a zeroed image with a 256 MiB limit per decoded frame.
    ///
    /// # Errors
    /// Returns an error for excessive dimensions, arithmetic overflow or allocation failure.
    pub fn allocate(size: PixelSize) -> io::Result<Self> {
        Self::blank(size, ColorType::Rgba8)
    }

    pub(crate) fn blank(size: PixelSize, color: ColorType) -> io::Result<Self> {
        let len = Self::byte_len(size, color)?;
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(len).map_err(io::Error::other)?;
        pixels.resize(len, 0);
        Self::packed(size, color, pixels)
    }

    fn destination(&self, size: PixelSize) -> io::Result<Self> {
        let mut out = Self::blank(size, self.color)?;
        out.status = self.status;
        Ok(out)
    }

    /// Returns how the decoder handled the embedded color profile.
    pub fn color_status(&self) -> ColorStatus {
        self.status
    }

    /// Returns the channel order and bits per channel of the editable pixels.
    pub fn pixel_format(&self) -> &'static str {
        match self.color {
            ColorType::L8 => "Gray8",
            ColorType::La8 => "GrayA8",
            ColorType::Rgb8 => "RGB8",
            ColorType::Rgba8 => "RGBA8",
            ColorType::L16 => "Gray16",
            ColorType::La16 => "GrayA16",
            ColorType::Rgb16 => "RGB16",
            ColorType::Rgba16 => "RGBA16",
            _ => unreachable!("only integer layouts enter the frame"),
        }
    }

    /// Returns the decoded layout without changing or copying the frame.
    #[must_use]
    pub fn layout(&self) -> PixelLayout {
        match self.color {
            ColorType::L8 => PixelLayout::Gray8,
            ColorType::La8 => PixelLayout::GrayA8,
            ColorType::Rgb8 => PixelLayout::Rgb8,
            ColorType::Rgba8 => PixelLayout::Rgba8,
            ColorType::L16 => PixelLayout::Gray16,
            ColorType::La16 => PixelLayout::GrayA16,
            ColorType::Rgb16 => PixelLayout::Rgb16,
            ColorType::Rgba16 => PixelLayout::Rgba16,
            _ => unreachable!("only integer layouts enter the frame"),
        }
    }

    /// Borrows the decoded pixels for a presenter or another read-only consumer.
    #[must_use]
    pub fn view(&self) -> FrameView<'_> {
        FrameView {
            size: self.size,
            layout: self.layout(),
            pixels: &self.pixels,
        }
    }

    /// Borrows pixels only when the frame already matches the display layout.
    pub fn rgba8(&self) -> Option<&[u8]> {
        (self.color == ColorType::Rgba8).then_some(&self.pixels)
    }

    /// Borrows one luminance byte per pixel, excluding alpha and 16-bit layouts.
    pub fn gray8(&self) -> Option<&[u8]> {
        (self.color == ColorType::L8).then_some(&self.pixels)
    }

    /// Borrows opaque, tightly packed red, green and blue bytes in that order.
    pub fn rgb8(&self) -> Option<&[u8]> {
        (self.color == ColorType::Rgb8).then_some(&self.pixels)
    }

    /// Copies a region without resampling or changing the original.
    ///
    /// # Errors
    /// Rejects regions outside the source and reports allocation failures.
    pub fn cropped(&self, region: CropRect) -> io::Result<Self> {
        let CropRect { x, y, size } = region;
        if !region.fits_within(self.size) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut out = self.destination(size)?;
        let bpp = usize::from(self.color.bytes_per_pixel());
        let stride = self.size.width.get() as usize * bpp;
        let start = x as usize * bpp;
        let width = size.width.get() as usize * bpp;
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
    pub fn rotated(&self, turn: QuarterTurn) -> io::Result<Self> {
        let PixelSize { width, height } = self.size;
        let mut out = self.destination(PixelSize {
            width: height,
            height: width,
        })?;
        let (w, h) = (width.get() as usize, height.get() as usize);
        let bpp = usize::from(self.color.bytes_per_pixel());
        // Work in short strips to keep adjacent output columns in cache on large frames.
        const STRIP: usize = 32;
        for start in (0..w).step_by(STRIP) {
            for y in 0..h {
                for x in start..w.min(start + STRIP) {
                    let index = match turn {
                        QuarterTurn::Right => x * h + (h - 1 - y),
                        QuarterTurn::Left => (w - 1 - x) * h + y,
                    };
                    let src = (y * w + x) * bpp;
                    let dst = index * bpp;
                    out.pixels[dst..dst + bpp].copy_from_slice(&self.pixels[src..src + bpp]);
                }
            }
        }
        out.opaque = self.opaque;
        Ok(out)
    }

    pub(crate) fn mirror_in_place(&mut self, direction: Flip) {
        fn reverse_units(bytes: &mut [u8], unit: usize) {
            let mut units = bytes.chunks_exact_mut(unit);
            while let (Some(a), Some(b)) = (units.next(), units.next_back()) {
                a.swap_with_slice(b);
            }
        }

        let bpp = usize::from(self.color.bytes_per_pixel());
        let stride = self.size.width.get() as usize * bpp;
        match direction {
            Flip::Horizontal => {
                for row in self.pixels.chunks_exact_mut(stride) {
                    reverse_units(row, bpp);
                }
            }
            Flip::Vertical => reverse_units(&mut self.pixels, stride),
        }
    }

    /// Mirrors whole pixels into a new buffer, preserving the original and its alpha.
    ///
    /// # Errors
    /// Returns an error if the destination buffer cannot be allocated.
    pub fn flipped(&self, direction: Flip) -> io::Result<Self> {
        let mut out = self.destination(self.size)?;
        let bpp = usize::from(self.color.bytes_per_pixel());
        let stride = self.size.width.get() as usize * bpp;
        let rows = self.pixels.chunks_exact(stride);
        let target = out.pixels.chunks_exact_mut(stride);
        match direction {
            Flip::Horizontal => {
                for (src, dst) in rows.zip(target) {
                    let pixels = src.chunks_exact(bpp).rev();
                    for (to, from) in dst.chunks_exact_mut(bpp).zip(pixels) {
                        to.copy_from_slice(from);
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

    /// Exposes the packed bytes without changing their layout. Invalidates the opacity hint.
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        self.opaque = None;
        &mut self.pixels
    }

    /// Scans the alpha channel once on the decoding worker to skip background painting.
    pub fn refresh_opacity(&mut self) {
        if self.color != ColorType::Rgba8 {
            let bpp = usize::from(self.color.bytes_per_pixel());
            let alpha = bpp / usize::from(self.color.channel_count());
            self.opaque = Some(
                !self.color.has_alpha()
                    || self
                        .pixels
                        .chunks_exact(bpp)
                        .all(|p| p[bpp - alpha..].iter().all(|&b| b == 255)),
            );
            return;
        }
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

    /// Reports whether any pixel has less than full alpha, or `None` before a scan.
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
    fn exposes_layout_without_copying_samples() {
        let frame = PixelFrame::packed(
            PixelSize::new(2, 1).unwrap(),
            ColorType::Rgb8,
            vec![1, 2, 3, 4, 5, 6],
        )
        .unwrap();
        let view = frame.view();
        assert_eq!(view.layout(), PixelLayout::Rgb8);
        assert_eq!(view.size(), PixelSize::new(2, 1).unwrap());
        assert_eq!(view.stride(), 6);
        assert_eq!(view.pixels(), frame.pixels());
    }

    #[test]
    fn crop_copies_exact_rows_rechecks_alpha_and_rejects_outside_bounds() {
        let pixels: Vec<_> = (0..9)
            .flat_map(|n| [n, 7, 8, if n == 4 { 31 } else { 255 }])
            .collect();
        let mut image =
            PixelFrame::from_pixels(PixelSize::new(3, 3).unwrap(), pixels.clone()).unwrap();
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
                io::ErrorKind::InvalidInput
            );
        }
        assert_eq!(image.pixels(), pixels);
    }

    #[test]
    fn flips_move_complete_pixels_and_are_their_own_inverse() {
        let pixels: Vec<_> = (1..=6).flat_map(|n| [n, 7, 8, 255 - n]).collect();
        let image = PixelFrame::from_pixels(PixelSize::new(3, 2).unwrap(), pixels.clone()).unwrap();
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
            PixelFrame::from_pixels(PixelSize::new(35, 1).unwrap(), [0, 1, 2, 255].repeat(35))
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
        assert!(PixelFrame::from_pixels(size, vec![0; 23]).is_err());
        let pixels = (1..=6).flat_map(|v| [v, 20, 30, 255 - v]).collect();
        let image = PixelFrame::from_pixels(size, pixels).unwrap();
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
        let mut image = PixelFrame::allocate(PixelSize::new(2, 1).unwrap()).unwrap();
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
                PixelFrame::allocate(size).err().unwrap().kind(),
                io::ErrorKind::FileTooLarge
            );
        }
        assert_eq!(
            PixelFrame::allocate(PixelSize::new(3, 2).unwrap())
                .unwrap()
                .pixels()
                .len(),
            24
        );
    }
}
