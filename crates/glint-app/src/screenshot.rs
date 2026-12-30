//! Windows screenshot sessions. Only explicit commands schedule a desktop read.

mod output;

use cpui::{Frame, Options, Rect, Ui, Window};
use glint_core::image::{CropRect, DesktopRect};
use glint_media::PixelFrame;
use glint_platform::{DesktopMonitor, DisplaySource};
use glint_ui::screenshot::{Decision, Selection};
use std::{io, sync::Arc};

// At most 128 MiB of frozen RGBA and 128 MiB of output. This excludes OS and UI surfaces.
const MAX_CAPTURE_PIXELS: usize = PixelFrame::MAX_PIXELS / 2;

#[derive(Debug, Clone, Copy)]
struct OverlayPlacement {
    window: Window,
    tag: u32,
    desktop: DesktopRect,
    logical_origin: (f32, f32),
    logical_size: (f32, f32),
    scale: f32,
}

struct Overlay {
    placement: OverlayPlacement,
    image: PixelFrame,
}

#[derive(Clone, PartialEq)]
struct Topology {
    sources: Vec<DisplaySource>,
    monitors: Vec<DesktopMonitor>,
}

impl Topology {
    fn read() -> io::Result<Self> {
        Ok(Self {
            sources: glint_platform::active_display_sources()?,
            monitors: glint_platform::active_desktop_monitors()?,
        })
    }

    fn validate(&self, current: &Self) -> io::Result<()> {
        if self != current {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "display configuration changed",
            ));
        }
        Ok(())
    }
}

pub(crate) enum Output {
    Frozen(Box<Session>),
    Selected(PixelFrame),
    Published,
    Record(crate::recording::Region),
}

pub(crate) struct Session {
    topology: Topology,
    overlays: Arc<[Overlay]>,
    selection: Selection,
}

pub(crate) fn freeze() -> io::Result<Output> {
    let topology = Topology::read()?;
    let bounds: Vec<_> = topology
        .sources
        .iter()
        .map(DisplaySource::desktop_bounds)
        .collect();
    let placements = map_sources(&bounds, &topology.monitors)?;
    // Keep manual selection available even if Windows cannot provide snap candidates.
    let windows = glint_platform::visible_window_bounds().unwrap_or_else(|error| {
        eprintln!("Glint screenshot window bounds: {}", error.kind());
        Vec::new()
    });
    let displays: Vec<_> = placements.iter().map(|p| p.desktop).collect();
    let images = capture(&displays)?;
    let selection = Selection::new(displays, windows).ok_or(io::ErrorKind::InvalidData)?;
    topology.validate(&Topology::read()?)?;
    let overlays = placements
        .into_iter()
        .zip(images)
        .map(|(placement, image)| Overlay { placement, image })
        .collect();
    Ok(Output::Frozen(Box::new(Session {
        topology,
        overlays,
        selection,
    })))
}

fn capture(bounds: &[DesktopRect]) -> io::Result<Vec<PixelFrame>> {
    let pixels = bounds.iter().try_fold(0_usize, |total, rect| {
        let size = rect.size();
        let pixels = (size.width.get() as usize).checked_mul(size.height.get() as usize)?;
        total.checked_add(pixels)
    });
    if pixels.is_none_or(|pixels| pixels > MAX_CAPTURE_PIXELS) {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    bounds
        .iter()
        .copied()
        .map(glint_platform::capture_desktop)
        .collect()
}

impl Session {
    pub(crate) fn windows(&self) -> impl Iterator<Item = Window> + '_ {
        self.overlays.iter().map(|overlay| overlay.placement.window)
    }

    pub(crate) fn open(&self, title: &str) -> impl Iterator<Item = (Window, Options)> {
        self.overlays.iter().map(move |overlay| {
            let placement = overlay.placement;
            let options = Options::new(title)
                .position(placement.logical_origin.0, placement.logical_origin.1)
                .size(placement.logical_size.0, placement.logical_size.1)
                .resizable(false)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true);
            (placement.window, options)
        })
    }

    pub(crate) fn cancel(&mut self) {
        self.selection.cancel();
    }

    pub(crate) fn decision(&self) -> Option<Decision> {
        self.selection.decision()
    }

    pub(crate) fn publishing(&self) -> bool {
        matches!(
            self.selection.decision(),
            Some(Decision::Save(..) | Decision::Copy(_))
        )
    }

    pub(crate) fn show(&mut self, ui: &mut Ui<'_>) -> bool {
        let Some(overlay) = self
            .overlays
            .iter()
            .find(|overlay| overlay.placement.window == ui.window())
        else {
            return false;
        };
        // Confirmed writes own their results through shutdown. The worker checks the
        // frozen layout before composition. Do not replace its decision with Cancel.
        if self.publishing() {
            let p = overlay.placement;
            self.selection.show(ui, p.tag, p.desktop);
            return true;
        }
        // CPUI invalidates this cached list on display changes. Never remap a frozen
        // selection onto a different layout, or read the real desktop in a layout pass.
        let screens = ui.monitors();
        if screens.len() != self.overlays.len()
            || self.overlays.iter().any(|overlay| {
                let p = overlay.placement;
                !screens.iter().any(|screen| {
                    screen.scale == p.scale
                        && screen.bounds
                            == Rect::new(
                                p.logical_origin.0,
                                p.logical_origin.1,
                                p.logical_size.0,
                                p.logical_size.1,
                            )
                })
            })
        {
            self.cancel();
            ui.waker().wake();
            return true;
        }
        let p = overlay.placement;
        self.selection.show(ui, p.tag, p.desktop);
        true
    }

    pub(crate) fn paint(&self, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        if let Some(overlay) = self
            .overlays
            .iter()
            .find(|overlay| overlay.placement.tag == tag)
        {
            self.selection
                .paint(frame, rect, overlay.placement.desktop, &overlay.image);
        }
    }

    pub(crate) fn prepare(
        &self,
        decision: Decision,
    ) -> impl FnOnce() -> io::Result<Output> + Send + use<> {
        let topology = self.topology.clone();
        let overlays = Arc::clone(&self.overlays);
        let marks = self.selection.annotations().to_vec();
        move || {
            topology.validate(&Topology::read()?)?;
            if let Decision::Record(area, path) = decision {
                if !marks.is_empty() {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                let bounds = topology
                    .monitors
                    .iter()
                    .map(|m| m.bounds())
                    .find(|&screen| glint_media::video::recording_size(screen, area).is_ok())
                    .ok_or(io::ErrorKind::Unsupported)?;
                if path.try_exists()? {
                    return Err(io::ErrorKind::AlreadyExists.into());
                }
                return Ok(Output::Record(crate::recording::Region {
                    sources: topology.sources,
                    bounds,
                    area,
                    path,
                }));
            }
            output::finish(&overlays, &marks, decision, glint_platform::copy_screenshot)
        }
    }

    pub(crate) fn retry(&mut self, error: io::ErrorKind) {
        self.selection.retry(error);
    }
}

fn compose(overlays: &[Overlay], selection: DesktopRect) -> io::Result<PixelFrame> {
    let size = selection.size();
    let count = (size.width.get() as usize).checked_mul(size.height.get() as usize);
    if count.is_none_or(|count| count > MAX_CAPTURE_PIXELS) {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    // Most screenshots are wholly on one display. Reuse the editor's row-copy path.
    if let Some(overlay) = overlays
        .iter()
        .find(|overlay| overlay.placement.desktop.intersection(selection) == Some(selection))
    {
        let desktop = overlay.placement.desktop;
        if overlay.image.size() != desktop.size() || overlay.image.rgba8().is_none() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        return overlay.image.cropped(CropRect {
            x: selection.origin().0.abs_diff(desktop.origin().0),
            y: selection.origin().1.abs_diff(desktop.origin().1),
            size,
        });
    }
    let mut image = PixelFrame::allocate(size)?;
    let output = image.pixels_mut();
    // Uncovered pixels between staggered monitors are opaque black.
    let mut covered = false;
    for pixel in output.as_chunks_mut::<4>().0 {
        pixel[3] = 255;
    }
    for overlay in overlays {
        let Some(part) = selection.intersection(overlay.placement.desktop) else {
            continue;
        };
        if overlay.image.size() != overlay.placement.desktop.size() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        covered = true;
        let source = overlay
            .image
            .rgba8()
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
        let (part_x, part_y) = part.origin();
        let (screen_x, screen_y) = overlay.placement.desktop.origin();
        let (selection_x, selection_y) = selection.origin();
        let width = part.size().width.get() as usize;
        let height = part.size().height.get() as usize;
        let source_x = part_x.abs_diff(screen_x) as usize;
        let source_y = part_y.abs_diff(screen_y) as usize;
        let target_x = part_x.abs_diff(selection_x) as usize;
        let target_y = part_y.abs_diff(selection_y) as usize;
        let source_stride = overlay.image.size().width.get() as usize * 4;
        let target_stride = size.width.get() as usize * 4;
        let row_bytes = width.checked_mul(4).ok_or(io::ErrorKind::FileTooLarge)?;
        for row in 0..height {
            let from = (source_y + row)
                .checked_mul(source_stride)
                .and_then(|offset| offset.checked_add(source_x * 4))
                .ok_or(io::ErrorKind::InvalidData)?;
            let to = (target_y + row)
                .checked_mul(target_stride)
                .and_then(|offset| offset.checked_add(target_x * 4))
                .ok_or(io::ErrorKind::InvalidData)?;
            let source_row = source
                .get(from..from + row_bytes)
                .ok_or(io::ErrorKind::InvalidData)?;
            let target_row = output
                .get_mut(to..to + row_bytes)
                .ok_or(io::ErrorKind::InvalidData)?;
            target_row.copy_from_slice(source_row);
        }
    }
    if !covered {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    image.refresh_opacity();
    Ok(image)
}

#[derive(Debug, Clone, Copy)]
struct Screen {
    desktop: DesktopRect,
    logical_x: f32,
    logical_y: f32,
    logical_width: f32,
    logical_height: f32,
    scale: f32,
    primary: bool,
}

impl Screen {
    fn new(monitor: DesktopMonitor) -> Self {
        let desktop = monitor.bounds();
        let origin = desktop.origin();
        let size = desktop.size();
        let scale = monitor.dpi() as f32 / 96.0;
        Self {
            desktop,
            logical_x: origin.0 as f32 / scale,
            logical_y: origin.1 as f32 / scale,
            logical_width: size.width.get() as f32 / scale,
            logical_height: size.height.get() as f32 / scale,
            scale,
            primary: monitor.primary(),
        }
    }

    fn logical_point(self, point: (i32, i32)) -> (f32, f32) {
        let (x, y) = self.desktop.origin();
        (
            self.logical_x + (point.0 as f32 - x as f32) / self.scale,
            self.logical_y + (point.1 as f32 - y as f32) / self.scale,
        )
    }
}

/// Mirrors CPUI 0.4.3's Windows logical screen layout for exact borderless placement.
fn map_sources(
    source_bounds: &[Option<DesktopRect>],
    monitors: &[DesktopMonitor],
) -> io::Result<Vec<OverlayPlacement>> {
    if monitors.is_empty() || monitors.len() != source_bounds.len() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // A clone group can omit its source mode. After matching every known rectangle,
    // the remaining distinct monitor rectangles are still needed exactly once.
    let mut unmatched: Vec<_> = monitors
        .iter()
        .copied()
        .map(DesktopMonitor::bounds)
        .collect();
    for bounds in source_bounds.iter().flatten() {
        let index = unmatched
            .iter()
            .position(|candidate| candidate == bounds)
            .ok_or(io::ErrorKind::InvalidData)?;
        unmatched.swap_remove(index);
    }
    for (index, monitor) in monitors.iter().enumerate() {
        if monitor.dpi() == 0
            || monitors[..index]
                .iter()
                .any(|other| other.bounds().intersection(monitor.bounds()).is_some())
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    let mut screens: Vec<_> = monitors.iter().copied().map(Screen::new).collect();
    let primary = screens
        .iter()
        .position(|screen| screen.primary)
        .unwrap_or(0);
    layout(&mut screens, primary);
    screens
        .into_iter()
        .enumerate()
        .map(|(index, screen)| {
            // Reserve a separate paint tag range from the viewer and video canvas.
            let id = u32::try_from(index).map_err(|_| io::ErrorKind::FileTooLarge)?;
            Ok(OverlayPlacement {
                window: Window::named(("screenshot-selection", index)),
                tag: 0x5343_0000_u32
                    .checked_add(id)
                    .ok_or(io::ErrorKind::FileTooLarge)?,
                desktop: screen.desktop,
                logical_origin: (screen.logical_x, screen.logical_y),
                logical_size: (screen.logical_width, screen.logical_height),
                scale: screen.scale,
            })
        })
        .collect()
}

fn layout(screens: &mut [Screen], primary: usize) {
    let mut placed = vec![false; screens.len()];
    placed[primary] = true;
    let mut next = vec![primary];
    while let Some(parent) = next.pop() {
        for child in 0..screens.len() {
            if placed[child] {
                continue;
            }
            if let Some((x, y)) = beside(screens[parent], screens[child]) {
                (screens[child].logical_x, screens[child].logical_y) = (x, y);
                placed[child] = true;
                next.push(child);
            }
        }
    }
}

fn beside(parent: Screen, child: Screen) -> Option<(f32, f32)> {
    let p = parent.desktop;
    let c = child.desktop;
    let (px, py) = p.origin();
    let (pr, pb) = p.end();
    let (cx, cy) = c.origin();
    let (cr, cb) = c.end();
    let (width, height) = (child.logical_width, child.logical_height);
    let (x, y) = parent.logical_point((cx, cy));
    if cy < pb && py < cb {
        if cx == pr {
            return Some((parent.logical_x + parent.logical_width, y));
        }
        if cr == px {
            return Some((parent.logical_x - width, y));
        }
    }
    if cx < pr && px < cr {
        if cy == pb {
            return Some((x, parent.logical_y + parent.logical_height));
        }
        if cb == py {
            return Some((x, parent.logical_y - height));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use glint_core::image::PixelSize;

    fn monitor(x: i32, y: i32, width: u32, height: u32, dpi: u32, primary: bool) -> DesktopMonitor {
        DesktopMonitor::new(DesktopRect::new(x, y, width, height).unwrap(), dpi, primary).unwrap()
    }

    #[test]
    fn lays_out_left_and_right_displays_with_independent_dpi_scales() {
        let left = DesktopRect::new(-1600, -240, 1600, 1200).unwrap();
        let main = DesktopRect::new(0, 0, 1920, 1080).unwrap();
        let right = DesktopRect::new(1920, 0, 2560, 1440).unwrap();
        let placements = map_sources(
            &[Some(left), Some(main), Some(right)],
            &[
                monitor(-1600, -240, 1600, 1200, 144, false),
                monitor(0, 0, 1920, 1080, 96, true),
                monitor(1920, 0, 2560, 1440, 192, false),
            ],
        )
        .unwrap();
        assert_eq!(placements[0].logical_origin, (-1066.6666, -240.0));
        assert_eq!(placements[1].logical_origin, (0.0, 0.0));
        assert_eq!(placements[2].logical_origin, (1920.0, 0.0));
        assert_eq!(placements[0].logical_size, (1600.0 / 1.5, 800.0));
        assert_eq!(placements[2].logical_size, (1280.0, 720.0));
    }

    #[test]
    fn positions_a_staggered_monitor_against_its_parent_in_logical_pixels() {
        let source = DesktopRect::new(1920, 360, 2560, 1440).unwrap();
        let placements = map_sources(
            &[Some(source), DesktopRect::new(0, 0, 1920, 1080)],
            &[
                monitor(0, 0, 1920, 1080, 96, true),
                monitor(1920, 360, 2560, 1440, 192, false),
            ],
        )
        .unwrap();
        assert_eq!(placements[1].logical_origin, (1920.0, 360.0));
    }

    #[test]
    fn refuses_missing_or_ambiguous_source_to_monitor_matches() {
        let monitor = monitor(0, 0, 1920, 1080, 96, true);
        assert_eq!(
            map_sources(&[None], &[monitor]).unwrap()[0].desktop,
            monitor.bounds()
        );
        assert!(map_sources(&[None], &[monitor, monitor]).is_err());
        assert!(map_sources(&[None, None], &[monitor, monitor]).is_err());
        assert!(map_sources(&[], &[monitor]).is_err());
        assert!(
            map_sources(
                &[Some(DesktopRect::new(-1920, 0, 1920, 1080).unwrap())],
                &[monitor]
            )
            .is_err()
        );
        assert!(map_sources(&[], &[]).is_err());
    }

    #[test]
    fn composition_keeps_negative_origins_and_fills_monitor_gaps_black() {
        let first = DesktopRect::new(-2, 0, 1, 1).unwrap();
        let second = DesktopRect::new(0, 0, 1, 1).unwrap();
        let image =
            |pixels| PixelFrame::from_pixels(PixelSize::new(1, 1).unwrap(), pixels).unwrap();
        let overlays = vec![
            Overlay {
                placement: OverlayPlacement {
                    window: Window::named(1),
                    tag: 1,
                    desktop: first,
                    logical_origin: (-2.0, 0.0),
                    logical_size: (1.0, 1.0),
                    scale: 1.0,
                },
                image: image(vec![255, 0, 0, 255]),
            },
            Overlay {
                placement: OverlayPlacement {
                    window: Window::named(2),
                    tag: 2,
                    desktop: second,
                    logical_origin: (0.0, 0.0),
                    logical_size: (1.0, 1.0),
                    scale: 1.0,
                },
                image: image(vec![0, 0, 255, 255]),
            },
        ];
        let output = compose(&overlays, DesktopRect::new(-2, 0, 3, 1).unwrap()).unwrap();
        assert_eq!(output.size(), PixelSize::new(3, 1).unwrap());
        assert_eq!(
            output.pixels(),
            &[255, 0, 0, 255, 0, 0, 0, 255, 0, 0, 255, 255]
        );
    }

    #[test]
    fn rejects_dpi_or_geometry_changes_before_publishing_the_selection() {
        let layout = |dpi, x| Topology {
            monitors: vec![monitor(x, -1080, 1080, 1920, dpi, false)],
            sources: Vec::new(),
        };
        let frozen = layout(120, -1080);
        frozen.validate(&layout(120, -1080)).unwrap();
        for changed in [layout(144, -1080), layout(120, 1920)] {
            assert_eq!(
                frozen.validate(&changed).unwrap_err().kind(),
                io::ErrorKind::Interrupted
            );
        }
    }

    #[test]
    fn joins_clipped_rows_and_keeps_different_dpi_sources_at_native_resolution() {
        let screens = [
            monitor(-3, -1, 3, 3, 144, false),
            monitor(0, 0, 2, 2, 96, true),
        ];
        let placements = map_sources(
            &[Some(screens[1].bounds()), Some(screens[0].bounds())],
            &screens,
        )
        .unwrap();
        let mut overlays: Vec<_> = placements
            .into_iter()
            .enumerate()
            .map(|(index, placement)| {
                let size = placement.desktop.size();
                let pixels = (0..size.width.get() * size.height.get())
                    .flat_map(|n| [index as u8, n as u8, 0, 255])
                    .collect();
                Overlay {
                    placement,
                    image: PixelFrame::from_pixels(size, pixels).unwrap(),
                }
            })
            .collect();
        let combined = compose(&overlays, DesktopRect::new(-1, 0, 2, 2).unwrap()).unwrap();
        assert_eq!(
            combined.pixels(),
            &[0, 5, 0, 255, 1, 0, 0, 255, 0, 8, 0, 255, 1, 2, 0, 255]
        );
        assert_eq!(combined.has_transparency(), Some(false));
        let single = DesktopRect::new(-2, 0, 1, 2).unwrap();
        assert_eq!(
            compose(&overlays, single).unwrap().pixels(),
            &[0, 4, 0, 255, 0, 7, 0, 255]
        );
        overlays[0].image = PixelFrame::allocate(PixelSize::new(1, 1).unwrap()).unwrap();
        assert!(
            matches!(compose(&overlays, single), Err(e) if e.kind() == io::ErrorKind::InvalidData)
        );
        assert!(
            matches!(compose(&overlays, DesktopRect::new(4, 4, 1, 1).unwrap()), Err(e) if e.kind() == io::ErrorKind::InvalidInput)
        );
        assert!(
            matches!(compose(&overlays, DesktopRect::new(0, 0, 8192, 4097).unwrap()), Err(e) if e.kind() == io::ErrorKind::FileTooLarge)
        );
    }

    #[test]
    fn capture_rejects_the_aggregate_budget_before_reading_pixels() {
        let bounds = vec![DesktopRect::new(0, 0, 4096, 4096).unwrap(); 3];
        assert!(
            matches!(capture(&bounds), Err(error) if error.kind() == io::ErrorKind::FileTooLarge)
        );
    }
}
