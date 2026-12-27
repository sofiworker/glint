//! Shared glass surfaces for controls floating over photos.
use super::Toolbar;
use cpui::{Color, Frame, Gradient, Rect, Style, Theme};
use glint_core::image::RgbaImage;

const RADIUS: f32 = 24.;
const WHITE: Color = Color::hex(0xffffff);

pub(super) fn theme(base: Theme) -> Theme {
    Theme {
        foreground: Color::hex(0x142033),
        muted: WHITE.alpha(0.42),
        radius: 16.,
        motion: base.motion,
        motion_effects: base.motion_effects,
        ..Theme::light()
    }
}

pub(super) fn row(opacity: f32) -> Style {
    // Tint only the surface. Icons and the zoom value stay opaque until the idle fade.
    let tint = Gradient::linear(175., WHITE.alpha(0.70), Color::hex(0xeaf3ff).alpha(0.56))
        .via(WHITE.alpha(0.54))
        .via_at(0.54);
    Style::row()
        .bg_gradient(tint)
        .border(1, WHITE.alpha(0.82))
        .rounded(RADIUS)
        .shadow(9, 2, Color::hex(0x203553).alpha(0.20))
        .opacity(opacity)
}

/// Blur only the visible control footprints, before CPUI paints the tint and icons.
/// Each offset pair samples the displayed photo symmetrically, avoiding a full-frame copy.
pub(super) fn frost(frame: &mut Frame<'_>, controls: &Toolbar, image: Rect, pixels: &RgbaImage) {
    const OFFSETS: [(f32, f32); 6] = [
        (1., 4.),
        (5., -2.),
        (3., 7.),
        (7., 3.),
        (2., -6.),
        (6., -5.),
    ];
    let size = pixels.size();
    let arrows = controls
        .arrows
        .into_iter()
        .flatten()
        .map(|r| (r, controls.arrow_opacity));
    let zoom = controls.bounds.map(|r| (r, controls.zoom_opacity));
    for (rect, opacity) in arrows.chain(zoom) {
        let area = rect.intersect(image);
        if area.w <= 0. || area.h <= 0. || !frame.damaged(area) {
            continue;
        }
        let scale = frame.scale();
        let clip = (
            (rect.x * scale).floor() as i32,
            (rect.y * scale).floor() as i32,
            (rect.right() * scale).ceil() as i32,
            (rect.bottom() * scale).ceil() as i32,
        );
        frame.within_rounded(rect, RADIUS, (0, 0), clip, |frame| {
            // Running mean, with the unshifted pixel retaining full weight as the control fades.
            let mut weight = 1. + (1. - opacity) * (OFFSETS.len() * 2) as f32;
            for (dx, dy) in OFFSETS {
                for sign in [-1., 1.] {
                    weight += opacity;
                    let shifted =
                        Rect::new(image.x + sign * dx, image.y + sign * dy, image.w, image.h);
                    frame.with_opacity(opacity / weight, |frame| {
                        frame.pixels_scaled(
                            shifted,
                            size.width.get(),
                            size.height.get(),
                            pixels.pixels(),
                            area,
                        );
                    });
                }
            }
        });
    }
}
