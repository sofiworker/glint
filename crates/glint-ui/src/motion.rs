//! CPUI motion for image surfaces. Geometry and edge constraints stay in glint-core.

use cpui::{Key, MotionEffect, Options, Spring, Ui};
use glint_core::{
    image::PixelSize,
    viewport::{Layout, Viewport},
};
use std::time::Duration;

/// Disables motion for both appearances of a window before it opens.
pub fn reduce_motion(options: &mut Options) {
    let (light, dark) = &mut options.themes;
    light.motion = 0.;
    dark.motion = 0.;
}

/// A single delayed wake starts the fade. Only CPUI's transition requests animation frames.
#[derive(Default)]
pub(crate) struct Toolbar {
    last_active: Option<Duration>,
    pointer: Option<(f32, f32)>,
    pub(crate) bar_opacity: f32,
    pub(crate) arrow_opacity: f32,
    pub(crate) bounds: Option<cpui::Rect>,
    pub(crate) arrows: Option<[cpui::Rect; 2]>,
}

impl Toolbar {
    /// A keyboard or accessibility activation can arrive without pointer motion.
    pub(crate) fn activated(&mut self, ui: &Ui<'_>) {
        self.last_active = Some(ui.elapsed());
    }

    /// Keep navigation visible under a parked pointer for repeated clicks.
    pub(crate) fn update(&mut self, ui: &mut Ui<'_>, menu_open: bool) {
        const IDLE: Duration = Duration::from_millis(1600);
        let now = ui.elapsed();
        let input = ui.input();
        let moved = input.pointer != self.pointer;
        self.pointer = input.pointer;
        let on_arrow = self
            .arrows
            .zip(input.pointer)
            .is_some_and(|(rects, (x, y))| rects.iter().any(|rect| rect.contains(x, y)));
        let on_bar = self
            .bounds
            .zip(input.pointer)
            .is_some_and(|(rect, (x, y))| rect.contains(x, y));
        let pinned = menu_open || (input.down && !on_arrow);
        if pinned || (moved && !on_arrow) || input.keys.contains(&Key::Tab) {
            self.last_active = Some(now);
        }
        let elapsed = now.saturating_sub(*self.last_active.get_or_insert(now));
        let visible = elapsed < IDLE;
        if visible && !pinned {
            ui.request_repaint_after(IDLE - elapsed);
        }
        self.bar_opacity = ui.animate("viewer-toolbar", if visible || on_bar { 1. } else { 0. });
        self.arrow_opacity = ui.animate(
            "viewer-navigation",
            if visible || on_arrow { 1. } else { 0. },
        );
    }
}

/// Fade in a replacement without retaining the previous full-resolution frame.
pub(crate) fn reveal(ui: &mut Ui<'_>, start: bool) -> f32 {
    const KEY: &str = "image-reveal";
    if start {
        ui.animate_with(KEY, 0., cpui::Motion::new(0.));
    }
    0.5 + 0.5 * ui.animate(KEY, 1.)
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Zoom {
    target: Viewport,
    shown: Viewport,
    origin: Viewport,
    anchor: (f32, f32),
}

impl Zoom {
    pub(crate) fn target(&self) -> Viewport {
        self.target
    }

    pub(crate) fn shown(&self) -> Viewport {
        self.shown
    }

    pub(crate) fn at(&mut self, layout: Layout, scale: f32, anchor: (f32, f32)) {
        self.target = layout.zoom_at(scale, anchor);
        self.origin = self.shown;
        self.anchor = anchor;
    }

    pub(crate) fn fit(&mut self, layout: Layout) {
        self.target = Viewport::default();
        self.origin = self.shown;
        self.anchor = layout.center();
    }

    /// Direct manipulation takes over at the visible position, discarding pending steps.
    pub(crate) fn snap(&mut self, view: Viewport) {
        self.target = view;
        self.shown = view;
    }

    /// Returns the visible geometry and the destination scale for repeated input.
    pub(crate) fn frame(
        &mut self,
        ui: &mut Ui<'_>,
        size: PixelSize,
        area: (f32, f32),
    ) -> Option<(Layout, f32)> {
        const KEY: &str = "image-zoom";
        let dpi = ui.scale_factor();
        let target = self.target.layout(size, area, dpi)?;
        // Log space gives each doubling the same response at every scale.
        let goal = target.zoom.log2();
        if self.shown == self.target || !ui.theme().motion_enabled(MotionEffect::Scroll) {
            ui.snap_spring(KEY, goal);
            self.shown = self.target;
            return Some((target, target.zoom));
        }

        // Travel about 98% of a step in 150 ms. CPUI preserves velocity between wheel events.
        let spring = Spring::critically_damped().frequency(40.);
        let step = ui.spring_with(KEY, goal, spring);
        if step == goal {
            self.shown = self.target;
            return Some((target, target.zoom));
        }
        // Repeatedly clamping the previous frame would drift when crossing the fit scale.
        let origin = self.origin.layout(size, area, dpi)?;
        self.shown = origin.zoom_at(step.exp2(), self.anchor);
        let shown = self.shown.layout(size, area, dpi)?;
        // CPUI's spring settles in log units. Stop redrawing a large canvas
        // once every edge has less than half a physical pixel left to travel.
        let (x, y, w, h) = shown.bounds;
        let (tx, ty, tw, th) = target.bounds;
        if [x - tx, y - ty, (x + w) - (tx + tw), (y + h) - (ty + th)]
            .iter()
            .all(|delta| delta.abs() * dpi < 0.5)
        {
            ui.snap_spring(KEY, goal);
            self.shown = self.target;
            return Some((target, target.zoom));
        }
        Some((shown, target.zoom))
    }
}
