//! Hit testing and manipulation in signed physical desktop coordinates.

use super::{DesktopRect, contains};
use cpui::CursorIcon;

pub(super) type Point = (i32, i32);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Edge {
    Low,
    High,
    Fixed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Draw,
    Move,
    Resize(Edge, Edge),
}

impl Mode {
    pub(super) fn hit(area: Option<DesktopRect>, point: Point, scale: f32) -> Self {
        let Some(area) = area else { return Self::Draw };
        let (left, top) = area.origin();
        let (right, bottom) = area.end();
        // Keep a six-logical-pixel target outside the rectangle and leave the center
        // draggable even when the selection is narrower than two normal handles.
        let radius = (6. * scale).round() as u32;
        let edge = |at: i32, low: i32, high: i32| {
            let slop = radius.min(low.abs_diff(high) / 3);
            if at < low {
                return (at.abs_diff(low) <= radius).then_some(Edge::Low);
            }
            if at >= high {
                return (at.abs_diff(high) <= radius).then_some(Edge::High);
            }
            Some(if at.abs_diff(low) < slop {
                Edge::Low
            } else if at.abs_diff(high) <= slop {
                Edge::High
            } else {
                Edge::Fixed
            })
        };
        match (edge(point.0, left, right), edge(point.1, top, bottom)) {
            (Some(Edge::Fixed), Some(Edge::Fixed)) => Self::Move,
            (Some(x), Some(y)) => Self::Resize(x, y),
            _ => Self::Draw,
        }
    }

    pub(super) fn cursor(self) -> CursorIcon {
        match self {
            Self::Draw => CursorIcon::Crosshair,
            Self::Move => CursorIcon::Move,
            Self::Resize(Edge::Fixed, _) => CursorIcon::ResizeVertical,
            Self::Resize(_, Edge::Fixed) => CursorIcon::ResizeHorizontal,
            Self::Resize(x, y) if x == y => CursorIcon::ResizeNwse,
            Self::Resize(..) => CursorIcon::ResizeNesw,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Drag {
    pub(super) owner: u32,
    pub(super) start: Point,
    pub(super) moved: bool,
    pub(super) original: Option<DesktopRect>,
    pub(super) mode: Mode,
}

impl Drag {
    pub(super) fn update(self, point: Point, bounds: DesktopRect) -> Option<DesktopRect> {
        let (x, y) = point;
        let (left, top) = bounds.origin();
        let (right, bottom) = bounds.end();
        if self.mode == Mode::Draw {
            return DesktopRect::between(self.start, (x.clamp(left, right), y.clamp(top, bottom)));
        }
        let delta = (
            i64::from(x) - i64::from(self.start.0),
            i64::from(y) - i64::from(self.start.1),
        );
        adjust(self.original?, self.mode, delta, bounds)
    }
}

// Widen before subtracting. A drag can run from a negative origin to any other display.
pub(super) fn adjust(
    area: DesktopRect,
    mode: Mode,
    delta: (i64, i64),
    bounds: DesktopRect,
) -> Option<DesktopRect> {
    let (a, b) = area.origin();
    let (c, d) = area.end();
    let (min_x, min_y) = bounds.origin();
    let (max_x, max_y) = bounds.end();
    let (horizontal, vertical) = match mode {
        Mode::Resize(horizontal, vertical) => (horizontal, vertical),
        Mode::Move => (Edge::Fixed, Edge::Fixed),
        Mode::Draw => return None,
    };
    let axis = |low: i32, high: i32, min: i32, max: i32, delta: i64, edge: Edge| {
        let (low, high, min, max) = (
            i64::from(low),
            i64::from(high),
            i64::from(min),
            i64::from(max),
        );
        let (low, high) = if mode == Mode::Move {
            let shift = delta.clamp(min - low, max - high);
            (low + shift, high + shift)
        } else {
            match edge {
                Edge::Low => ((low + delta).clamp(min, high - 1), high),
                Edge::High => (low, (high + delta).clamp(low + 1, max)),
                Edge::Fixed => (low, high),
            }
        };
        (low as i32, high as i32)
    };
    let (x, right) = axis(a, c, min_x, max_x, delta.0, horizontal);
    let (y, bottom) = axis(b, d, min_y, max_y, delta.1, vertical);
    DesktopRect::between((x, y), (right, bottom))
}

pub(super) fn window_at(windows: &[DesktopRect], point: Point) -> Option<DesktopRect> {
    windows
        .iter()
        .copied()
        .find(|&window| contains(window, point))
}
