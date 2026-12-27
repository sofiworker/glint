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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_images() {
        assert!(PixelSize::new(0, 1).is_none());
        assert!(PixelSize::new(1, 0).is_none());
        assert!(PixelSize::new(1, 1).is_some());
    }
}
