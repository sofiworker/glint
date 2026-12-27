//! Clip times are relative to the start of the media. The platform layer converts native time units.

use std::time::Duration;

/// A nonempty interval `[start, end)` so adjacent clips never overlap at the cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipRange {
    start: Duration,
    end: Duration,
}

impl ClipRange {
    /// Returns `None` for an empty or reversed range.
    ///
    /// ```
    /// use glint_core::video::ClipRange;
    /// use std::time::Duration;
    ///
    /// let end = Duration::from_secs(3);
    /// let clip = ClipRange::new(Duration::ZERO, end).expect("positive duration");
    /// assert_eq!(clip.end() - clip.start(), end);
    /// assert!(ClipRange::new(end, end).is_none());
    /// ```
    #[must_use]
    pub fn new(start: Duration, end: Duration) -> Option<Self> {
        (start < end).then_some(Self { start, end })
    }

    /// Returns the inclusive start time.
    #[must_use]
    pub fn start(self) -> Duration {
        self.start
    }

    /// Returns the exclusive end time.
    #[must_use]
    pub fn end(self) -> Duration {
        self.end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_increasing_timestamps() {
        let start = Duration::from_millis(200);
        let end = Duration::from_millis(201);
        assert!(ClipRange::new(start, start).is_none());
        assert!(ClipRange::new(end, start).is_none());
        let clip = ClipRange::new(start, end).unwrap();
        assert_eq!((clip.start(), clip.end()), (start, end));
    }
}
