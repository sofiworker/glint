use super::PixelSize;

/// A nonempty, half-open rectangle in physical desktop pixels. Origins may be negative.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesktopRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl DesktopRect {
    /// Rejects zero dimensions and edges outside the signed desktop coordinate space.
    #[must_use]
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Option<Self> {
        Self::edges(
            x,
            y,
            x.checked_add_unsigned(width)?,
            y.checked_add_unsigned(height)?,
        )
    }

    /// Normalizes a drag in either direction. An empty drag has no selection.
    #[must_use]
    pub fn between((x, y): (i32, i32), (u, v): (i32, i32)) -> Option<Self> {
        Self::edges(x.min(u), y.min(v), x.max(u), y.max(v))
    }

    fn edges(left: i32, top: i32, right: i32, bottom: i32) -> Option<Self> {
        (left < right && top < bottom).then_some(Self {
            left,
            top,
            right,
            bottom,
        })
    }

    /// Left and top edges, inclusive.
    #[must_use]
    pub const fn origin(self) -> (i32, i32) {
        (self.left, self.top)
    }

    /// Right and bottom edges, exclusive.
    #[must_use]
    pub const fn end(self) -> (i32, i32) {
        (self.right, self.bottom)
    }

    /// Dimensions in physical pixels.
    ///
    /// # Panics
    /// Cannot panic because every rectangle constructor requires strictly ordered edges.
    #[must_use]
    pub fn size(self) -> PixelSize {
        PixelSize::new(
            self.left.abs_diff(self.right),
            self.top.abs_diff(self.bottom),
        )
        .expect("a desktop rectangle has strictly ordered edges")
    }

    /// Returns the pixels common to both rectangles. Touching edges do not overlap.
    #[must_use]
    pub fn intersection(self, other: Self) -> Option<Self> {
        Self::edges(
            self.left.max(other.left),
            self.top.max(other.top),
            self.right.min(other.right),
            self.bottom.min(other.bottom),
        )
    }

    /// Smallest rectangle containing both inputs, including any space between them.
    #[must_use]
    pub fn enclosing(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clips_a_reverse_drag_across_a_negative_seam() {
        let left = DesktopRect::new(-1080, -300, 1080, 1920).unwrap();
        let right = DesktopRect::new(0, 0, 2560, 1440).unwrap();
        assert_eq!(left.intersection(right), None);
        let drag = DesktopRect::between((400, 200), (-50, -75)).unwrap();
        assert_eq!(drag.intersection(left), DesktopRect::new(-50, -75, 50, 275));
        assert_eq!(drag.intersection(right), DesktopRect::new(0, 0, 400, 200));
        assert_eq!(
            left.enclosing(right).size(),
            PixelSize::new(3640, 1920).unwrap()
        );
    }

    #[test]
    fn rejects_empty_and_overflowing_edges() {
        assert!(DesktopRect::between((4, 5), (4, 7)).is_none());
        assert!(DesktopRect::new(0, 0, 1, 0).is_none());
        assert!(DesktopRect::new(i32::MAX, 0, 1, 1).is_none());
        assert!(DesktopRect::new(0, 1, 1, i32::MAX as u32).is_none());
        let wide = DesktopRect::new(i32::MIN, 0, u32::MAX, 1).unwrap();
        assert_eq!(wide.size().width.get(), u32::MAX);
    }
}
