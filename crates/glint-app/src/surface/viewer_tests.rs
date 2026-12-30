//! Exercise the worker, its wakeup and the final CPUI composition together.

use super::*;
use cpui::{App, Frame, Key, Rect, Ui};
use cpui_test::{Harness, Role, Setup};
#[cfg(all(windows, feature = "sdl3"))]
use glint_core::image::PixelSize;
use glint_ui::{ImageResult, i18n};
use std::{
    fs,
    sync::{Mutex, mpsc},
    time::Duration,
};

// CPUI's translation catalog belongs to the process.
static LOCALE: Mutex<()> = Mutex::new(());

struct Window(Viewer);

impl App for Window {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        assert!(self.0.show(ui).is_none());
    }

    fn paint(&mut self, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        self.0.paint(tag, frame, rect);
    }
}

#[cfg(all(windows, feature = "sdl3"))]
struct VideoWindow(MediaSurface, Viewer);

#[cfg(all(windows, feature = "sdl3"))]
impl App for VideoWindow {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        assert!(self.1.show(ui).is_none());
    }

    fn paint(&mut self, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        if tag == Viewer::video_tag() {
            self.0.paint_video(&self.1, frame, rect).unwrap();
        }
    }
}

fn sample(gray: bool, x: usize, y: usize) -> [u8; 3] {
    let value = (x + y) as u8;
    if gray {
        [value; 3]
    } else {
        [x as u8, y as u8, value]
    }
}

fn pattern(gray: bool) -> PixelFrame {
    let path = std::env::temp_dir().join(format!("glint-surface-{}.png", std::process::id()));
    let mut encoder = png::Encoder::new(fs::File::create_new(&path).unwrap(), 1440, 440);
    encoder.set_color(if gray {
        png::ColorType::Grayscale
    } else {
        png::ColorType::Rgb
    });
    let channels = if gray { 1 } else { 3 };
    let mut pixels = Vec::with_capacity(1440 * 440 * channels);
    for y in 0..440 {
        for x in 0..1440 {
            pixels.extend_from_slice(&sample(gray, x, y)[..channels]);
        }
    }
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    let decoded = glint_media::decode_with_format(&path);
    fs::remove_file(path).unwrap();
    decoded.unwrap().0
}

fn paint_request(h: &mut Harness<Window>, surface: &mut MediaSurface, tasks: &mut Tasks) -> bool {
    let (tx, rx) = mpsc::channel();
    let mut queued = false;
    surface
        .update(&mut h.app.0, tasks, || {
            queued = true;
            cpui::Waker::new(move || tx.send(()).unwrap())
        })
        .unwrap();
    if queued {
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
    }
    surface
        .update(&mut h.app.0, tasks, || panic!("duplicate request"))
        .unwrap();
    h.settle();
    queued
}

fn activate_button(h: &mut Harness<Window>, label: &str, key: Key) {
    // Include the focusable canvas and any title bar controls in the traversal.
    for _ in 0..=h.all(Role::Button).len() + 2 {
        if h.focused().is_some_and(|item| item.name() == Some(label)) {
            // A keyboard user can pause before activating the focused button.
            h.advance(Duration::from_millis(1400));
            h.key(key);
            h.advance(Duration::from_millis(400));
            h.settle();
            return;
        }
        h.key(Key::Tab);
        h.settle();
    }
    panic!("Tab did not reach {label}");
}

fn draw(gray: bool, inject_failure: bool) -> Vec<u32> {
    let mut viewer = Viewer::default();
    viewer.finish(Ok(ImageResult::Opened(None, pattern(gray))));
    let mut h = Harness::with(Setup::new().size(720, 480).motion(false), Window(viewer));
    let mut surface = MediaSurface::new();
    let mut tasks = Tasks::default();
    h.settle();
    assert!(paint_request(&mut h, &mut surface, &mut tasks));
    #[cfg(all(windows, feature = "sdl3"))]
    assert!(matches!(surface.presenter, Presenter::Active(_)));
    if inject_failure {
        #[cfg(all(windows, feature = "sdl3"))]
        {
            // An out-of-bounds upload exercises a real presenter rejection
            // without relying on driver failure or breaking the viewer's job.
            let size = PixelSize::new(1, 1).unwrap();
            let invalid = CropRect { x: 1, y: 0, size };
            assert!(
                surface
                    .render_region(&PixelFrame::allocate(size).unwrap(), invalid)
                    .is_none()
            );
            assert!(matches!(surface.presenter, Presenter::Disabled));
        }
        surface.software = Some(|_, _, _| Err(io::Error::other("injected blit failure")));
    }
    h.click(Role::Button, "50%");
    h.settle();
    h.get(Role::Button, "100%");
    let queued = paint_request(&mut h, &mut surface, &mut tasks);
    assert_eq!(
        queued,
        inject_failure || !cfg!(all(windows, feature = "sdl3"))
    );
    assert_eq!(
        surface.software.is_some(),
        !inject_failure && SOFTWARE.is_some()
    );
    #[cfg(all(windows, feature = "sdl3"))]
    if !inject_failure {
        let Presenter::Active(presenter) = &surface.presenter else {
            panic!("native view did not reach SDL");
        };
        assert_eq!(presenter.size(), PixelSize::new(1080, 440).unwrap());
    }
    h.move_to((200., 120.));
    h.advance(Duration::from_secs(3));
    h.settle();
    assert!(h.find(Role::Button, "100%").is_none());
    // A centered view spans source columns 360..1080 below the 40 px title bar.
    let canvas = &h.snapshot().pixels[40 * 720..];
    assert_eq!(canvas.len(), 720 * 440);
    for (i, &pixel) in canvas.iter().enumerate() {
        let [r, g, b] = sample(gray, 360 + i % 720, i / 720);
        assert_eq!(
            pixel & 0xffffff,
            u32::from_be_bytes([0, r, g, b]),
            "pixel {i}"
        );
    }
    h.key(Key::Tab);
    h.settle();
    h.get(Role::Button, "100%");
    assert!(h.app.0.take_resize().is_none());
    let restored = h.snapshot().pixels.to_vec();
    activate_button(&mut h, "Full screen", Key::Enter);
    h.get(Role::Button, "Exit full screen");
    assert!(h.find(Role::Button, "Close viewer").is_none());
    activate_button(&mut h, "Exit full screen", Key::Space);
    h.get(Role::Button, "Close viewer");
    surface.detach();
    #[cfg(all(windows, feature = "sdl3"))]
    assert!(matches!(surface.presenter, Presenter::Pending));
    restored
}

#[test]
fn packed_pixels_and_floating_controls_survive_a_failed_blit() {
    let _locale = LOCALE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    i18n::translations().install();
    cpui::i18n::set_language("en-US");
    for gray in [true, false] {
        let normal = draw(gray, false);
        let recovered = draw(gray, true);
        assert!(normal == recovered, "recovery changed the composed frame");
    }
}

#[cfg(all(windows, feature = "sdl3"))]
#[test]
fn video_frame_is_visible_through_cpui_after_presenter_failure() {
    use glint_media::video::{VideoFrame, dimensions};
    use std::{path::PathBuf, sync::mpsc};

    let _locale = LOCALE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    i18n::translations().install();
    cpui::i18n::set_language("en-US");
    let frame = VideoFrame::nv12(
        dimensions(2, 2).unwrap(),
        Duration::ZERO,
        &[16, 235, 16, 235, 128, 128],
        2,
    )
    .unwrap();
    let mut surface = MediaSurface::new();
    surface.presenter = Presenter::Disabled;
    let mut tasks = Tasks::default();
    let (tx, rx) = mpsc::channel();
    surface
        .present_video(
            frame,
            &mut tasks,
            cpui::Waker::new(move || tx.send(()).unwrap()),
        )
        .unwrap();
    rx.recv_timeout(Duration::from_secs(5)).unwrap();

    let mut viewer = Viewer::default();
    viewer.enable_video();
    viewer.opening_video();
    viewer.video_frame(&PathBuf::from("cpu-fallback.webm"), Duration::ZERO);
    surface
        .update(&mut viewer, &mut tasks, || {
            panic!("recovery result is ready")
        })
        .unwrap();

    let mut h = Harness::with(
        Setup::new().size(720, 480).motion(false),
        VideoWindow(surface, viewer),
    );
    h.settle();
    let pixels = &h.snapshot().pixels;
    assert_eq!(pixels[100 * 720 + 220] & 0xffffff, 0x000000);
    assert_eq!(pixels[100 * 720 + 500] & 0xffffff, 0xffffff);
}

#[cfg(all(windows, feature = "sdl3"))]
#[test]
fn transparent_fit_and_native_views_match_the_checkerboard_and_controls_on_both_themes() {
    let _locale = LOCALE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    i18n::translations().install();
    cpui::i18n::set_language("en-US");
    for theme in [cpui::Theme::light(), cpui::Theme::dark()] {
        let render = |enabled: bool| {
            let mut image = PixelFrame::allocate(PixelSize::new(1440, 440).unwrap()).unwrap();
            for row in image.pixels_mut().as_chunks_mut::<{ 1440 * 4 }>().0 {
                let pixels = row.as_chunks_mut::<4>().0;
                pixels[..600].fill([200, 55, 37, 0]);
                pixels[600..840].fill([200, 55, 37, 128]);
                pixels[840..].fill([200, 55, 37, 255]);
            }
            image.refresh_opacity();
            let mut viewer = Viewer::default();
            viewer.finish(Ok(ImageResult::Opened(None, image)));
            let mut surface = MediaSurface::new();
            if !enabled {
                surface.presenter = Presenter::Disabled;
            }
            let mut tasks = Tasks::default();
            surface
                .update(&mut viewer, &mut tasks, || panic!("no layout yet"))
                .unwrap();
            let mut h = Harness::with(
                Setup::new().size(720, 480).theme(theme).motion(false),
                Window(viewer),
            );
            h.settle();
            assert!(paint_request(&mut h, &mut surface, &mut tasks));
            let fit = h.snapshot().pixels.to_vec();
            h.click(Role::Button, "50%");
            h.settle();
            assert!(!paint_request(&mut h, &mut surface, &mut tasks));
            if enabled {
                let Presenter::Active(presenter) = &surface.presenter else {
                    panic!("RGBA8 presentation failed");
                };
                assert_eq!(presenter.size(), PixelSize::new(1080, 440).unwrap());
            }
            h.get(Role::Button, "100%");
            assert!(h.app.0.take_resize().is_none());
            let native = h.snapshot().pixels.to_vec();
            let row = &native[240 * 720..];
            assert_ne!(
                row[40], row[50],
                "transparent pixels must reveal the checkerboard"
            );
            assert_ne!(row[40], row[300], "half alpha must tint the background");
            assert_eq!(row[600] & 0xffffff, 0xc83725);
            (fit, native)
        };
        let (fit, native) = render(true);
        let (reference_fit, reference_native) = render(false);
        assert!(
            fit == reference_fit,
            "SDL changed the filtered image or toolbar"
        );
        assert!(
            native == reference_native,
            "SDL changed the native image or toolbar"
        );
    }
}
