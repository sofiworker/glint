//! Source pixel dimensions for screenshots, images, and video frames, independent of UI scaling.

use std::num::NonZeroU32;

mod annotation;
pub use annotation::{Annotation, Annotations, DesktopPoint};
mod desktop;
pub use desktop::DesktopRect;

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

impl CropRect {
    /// Checks the entire region without adding an untrusted origin to its extent.
    #[must_use]
    pub fn fits_within(self, bounds: PixelSize) -> bool {
        self.size.width.get() <= bounds.width.get().saturating_sub(self.x)
            && self.size.height.get() <= bounds.height.get().saturating_sub(self.y)
    }
}

/// Source container identified by the decoder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Bmp,
    Gif,
    WebP,
    Tiff,
    Ico,
    Qoi,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_images() {
        assert!(PixelSize::new(0, 1).is_none());
        assert!(PixelSize::new(1, 0).is_none());
        assert!(PixelSize::new(1, 1).is_some());
    }

    #[test]
    fn region_can_touch_the_far_corner_but_cannot_wrap_around() {
        let bounds = PixelSize::new(10, 8).unwrap();
        let region = CropRect {
            x: 7,
            y: 6,
            size: PixelSize::new(3, 2).unwrap(),
        };
        assert!(region.fits_within(bounds));
        for (x, y) in [(8, 6), (7, 7), (u32::MAX, 0), (0, u32::MAX)] {
            assert!(!CropRect { x, y, ..region }.fits_within(bounds));
        }
    }
}
