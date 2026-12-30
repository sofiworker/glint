//! Reversible commands for one frozen screenshot. All positions are physical desktop pixels.

use super::DesktopRect;
use std::sync::Arc;

/// A point in the signed coordinate system of the frozen desktop.
pub type DesktopPoint = (i32, i32);

/// A single committed mark. Ink colors are packed as 0xRRGGBB.
/// Text deliberately has no debug representation because it can contain private content.
#[derive(Clone)]
pub enum Annotation {
    Rectangle(DesktopRect, u32),
    Arrow(DesktopPoint, DesktopPoint, u32),
    Pen(Arc<[DesktopPoint]>, u32),
    Label(DesktopPoint, Arc<str>, u32),
    /// Replace all pixels, independent of the source colors, including the edges.
    Mosaic(DesktopRect),
}

/// Bounded history for a single selection. A new mark drops the redo branch.
/// Reaching the limit rejects the next mark without removing any existing redaction.
#[derive(Default)]
pub struct Annotations {
    commands: Vec<Annotation>,
    cursor: usize,
}

impl Annotations {
    /// Upper bound for one desktop capture, including the redo branch.
    pub const MAX_MARKS: usize = 128;
    /// Bound the memory and replay cost of one freehand stroke.
    pub const MAX_POINTS: usize = 2048;
    /// Limit the single-line label by Unicode scalar count.
    pub const MAX_CHARS: usize = 128;

    /// Returns the visible commands in drawing order.
    #[must_use]
    pub fn visible(&self) -> &[Annotation] {
        &self.commands[..self.cursor]
    }

    /// Returns whether the next redo can restore a command.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        self.cursor < self.commands.len()
    }

    /// Records one action. Returns false for an empty, oversized or excess mark.
    #[must_use]
    pub fn push(&mut self, command: Annotation) -> bool {
        if self.cursor == Self::MAX_MARKS
            || !match &command {
                Annotation::Arrow(a, b, _) => a != b,
                Annotation::Pen(points, _) => (1..=Self::MAX_POINTS).contains(&points.len()),
                Annotation::Label(_, text, _) => {
                    !text.trim().is_empty()
                        && text.chars().count() <= Self::MAX_CHARS
                        && !text.contains(['\r', '\n'])
                }
                Annotation::Rectangle(..) | Annotation::Mosaic(_) => true,
            }
        {
            return false;
        }
        self.commands.truncate(self.cursor);
        self.commands.push(command);
        self.cursor += 1;
        true
    }

    /// Hides the latest command, retaining it for redo.
    pub fn undo(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    /// Restores the earliest undone command.
    pub fn redo(&mut self) {
        if self.can_redo() {
            self.cursor += 1;
        }
    }

    /// Releases the commands when the selection changes.
    pub fn clear(&mut self) {
        self.commands.clear();
        self.cursor = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_overflow_without_losing_masks_and_branches_only_on_success() {
        let mut h = Annotations::default();
        let mask = Annotation::Mosaic(DesktopRect::new(-5, 0, 8, 4).unwrap());
        for _ in 0..Annotations::MAX_MARKS {
            assert!(h.push(mask.clone()));
        }
        assert!(!h.push(mask.clone()));
        h.undo();
        assert!(!h.push(Annotation::Pen(
            vec![(0, 0); Annotations::MAX_POINTS + 1].into(),
            0
        )));
        assert!(!h.push(Annotation::Label((0, 0), "x".repeat(129).into(), 0)));
        assert!(!h.push(Annotation::Label((0, 0), "\n".into(), 0)));
        h.redo();
        h.redo();
        assert_eq!(h.visible().len(), Annotations::MAX_MARKS);
        assert!(matches!(h.visible().first(), Some(Annotation::Mosaic(_))));
        h.undo();
        assert!(h.push(Annotation::Label((1, 1), "label".into(), 0)));
        assert!(!h.can_redo());
        h.clear();
        h.undo();
        assert!(h.visible().is_empty() && !h.can_redo());
    }
}
