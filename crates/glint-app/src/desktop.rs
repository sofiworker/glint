use crate::{
    loader,
    surface::MediaSurface,
    task::{Single, Tasks},
};
use cpui::{App, AppControl, Bitmap, Frame, Options, Rect, Shortcut, Ui, Window, t};
use cpui_desktop::{Acquired, SingleInstance, Tray, TrayEvent, TrayItem, TrayMenu};
use glint_ui::{ImageRequest, Panel, Viewer, i18n};
use std::{ffi::OsStr, path::Path};

const APP_ID: &str = "io.github.sofiworker.glint";
const OPEN: &str = "open";
const IMAGE: &str = "image";
const PASTE: &str = "paste";
const QUIT: &str = "quit";
const ICON: &[u8] = include_bytes!("../assets/window.png");

/// Runs on the main thread. A second launch activates the existing instance unless
/// `--quit` requests shutdown. Keep a window open if the tray is unavailable so users can quit.
pub(crate) fn run() -> Result<(), Box<dyn std::error::Error>> {
    let Acquired::Held(instance) = SingleInstance::acquire(APP_ID)? else {
        return Ok(());
    };
    let launch = command(
        std::env::args_os().nth(1).as_deref(),
        &std::env::current_dir()?,
    );
    if matches!(launch, Command::Quit) {
        return Ok(());
    }
    i18n::translations().install();
    let app = Desktop {
        instance,
        tray: None,
        panel: Panel::new(
            Bitmap::from_png(ICON)
                .inspect_err(|e| eprintln!("Glint icon: {e:?}"))
                .ok(),
        ),
        launch: Some(launch),
        viewer: None,
        loader: loader::new(),
        #[cfg(all(windows, feature = "sdl3"))]
        playback: crate::playback::Playback::default(),
        surface: MediaSurface::new(),
        export: Single::default(),
        exit: None,
        tasks: Tasks::default(),
        request: None,
    };
    cpui::run_in_background(Options::new(i18n::app_name()).app_id(APP_ID), app)?;
    Ok(())
}

struct Desktop {
    instance: SingleInstance,
    tray: Option<Tray>,
    panel: Panel,
    launch: Option<Command>,
    viewer: Option<Viewer>,
    // Cancel the loader before the runtime drains its blocking work.
    loader: loader::Loader,
    #[cfg(all(windows, feature = "sdl3"))]
    playback: crate::playback::Playback,
    surface: MediaSurface,
    export: Single,
    exit: Option<Exit>,
    tasks: Tasks,
    request: Option<Command>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Exit {
    CloseViewer,
    Quit,
}

enum Command {
    Idle,
    Preferences,
    Pick,
    Paste,
    Image(ImageRequest),
    Quit,
}

fn command(arg: Option<&OsStr>, cwd: &Path) -> Command {
    match arg {
        None => Command::Idle,
        Some(arg) if arg == "--quit" => Command::Quit,
        Some(arg) if arg == "--open" => Command::Pick,
        Some(arg) if arg == "--show" => Command::Preferences,
        Some(arg) => Command::Image(ImageRequest::Open(cwd.join(arg))),
    }
}

fn localize(tray: &Tray) {
    tray.set_tooltip(&i18n::app_name());
    tray.set_menu(
        &TrayMenu::new()
            .item(TrayItem::new(
                IMAGE,
                if cfg!(all(windows, feature = "sdl3")) {
                    t!("open-media")
                } else {
                    t!("open-image")
                },
            ))
            .item(TrayItem::new(PASTE, t!("paste-image")))
            .item(TrayItem::new(OPEN, t!("tray-open")))
            .separator()
            .item(TrayItem::new(QUIT, t!("tray-quit"))),
    );
}

fn create_tray(icon: &Bitmap, app: &AppControl<'_>) -> Result<Tray, cpui_desktop::Error> {
    let tray = Tray::new(APP_ID, icon)?;
    tray.wake_with(app.waker());
    localize(&tray);
    Ok(tray)
}

impl App for Desktop {
    fn close_requested(&mut self, window: Window) -> bool {
        if window == Window::named(IMAGE) && self.viewer.as_ref().is_some_and(Viewer::is_saving) {
            self.exit.get_or_insert(Exit::CloseViewer);
            return false;
        }
        true
    }

    fn ui(&mut self, ui: &mut Ui<'_>) {
        let mut request = if ui.window() == Window::named(IMAGE) {
            self.viewer
                .as_mut()
                .and_then(|viewer| viewer.show(ui))
                .map(Command::Image)
        } else {
            if self.panel.show(ui)
                && let Some(tray) = &self.tray
            {
                localize(tray);
            }
            if ui.shortcut_pressed(Shortcut::command('v')) {
                Some(Command::Paste)
            } else {
                ui.shortcut_pressed(Shortcut::command('o'))
                    .then_some(Command::Pick)
            }
        };
        if let Some(path) = ui.dropped_files().first() {
            request = Some(Command::Image(ImageRequest::Open(path.clone())));
        }
        if request.is_some() {
            self.request = request;
            ui.waker().wake();
        }
    }

    fn paint(&mut self, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        let Some(viewer) = &mut self.viewer else {
            return;
        };
        if tag == Viewer::paint_tag() {
            viewer.paint(tag, frame, rect);
        }
        #[cfg(all(windows, feature = "sdl3"))]
        if tag == Viewer::video_tag()
            && viewer.showing_video()
            && let Err(error) = self.surface.paint_video(viewer, frame, rect)
        {
            self.playback.cancel();
            viewer.finish_video(Err(error));
        }
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        let window = Window::named(IMAGE);
        let viewer_open = app.windows().contains(&window);
        if self.viewer.is_some() && !viewer_open {
            self.viewer = None;
            self.loader.cancel();
            #[cfg(all(windows, feature = "sdl3"))]
            self.playback.cancel();
            self.surface.detach();
            self.request = None;
        }
        if self.panel.take_quit() {
            self.exit = Some(Exit::Quit);
        }
        let mut request = self.request.take().unwrap_or(Command::Idle);
        if let Some(launch) = self.launch.take() {
            self.instance.wake_with(app.waker());
            self.tray = self.panel.icon().and_then(|icon| {
                create_tray(icon, app)
                    .inspect_err(|e| eprintln!("Glint tray: {e}"))
                    .ok()
            });
            self.panel.set_resident(self.tray.is_some());
            request = launch;
        } else if self.tray.is_none() && app.windows().is_empty() {
            self.exit = Some(Exit::Quit);
        }

        for activation in self.instance.activations() {
            request = command(
                activation.args().first().map(|s| s.as_os_str()),
                activation.cwd(),
            );
            if matches!(request, Command::Quit) {
                self.exit = Some(Exit::Quit);
                break;
            }
            if matches!(request, Command::Idle) {
                request = Command::Preferences;
            }
        }
        for event in self.tray.iter().flat_map(Tray::events) {
            match event {
                TrayEvent::Clicked => request = Command::Preferences,
                TrayEvent::Menu(id) if id == OPEN => request = Command::Preferences,
                TrayEvent::Menu(id) if id == IMAGE => request = Command::Pick,
                TrayEvent::Menu(id) if id == PASTE => request = Command::Paste,
                TrayEvent::Menu(id) if id == QUIT => {
                    self.exit = Some(Exit::Quit);
                    break;
                }
                _ => {}
            }
        }
        // A confirmed save has a dedicated slot and cannot be replaced by a
        // simultaneous drop, tray command or activation from another process.
        if let Some(viewer) = &mut self.viewer {
            let result = if let Some((path, image)) = viewer.take_export() {
                self.export
                    .start(&mut self.tasks, app.waker(), move || {
                        glint_platform::save_png_copy(&path, &image)
                    })
                    .err()
                    .map(Err)
            } else {
                self.export.take_result()
            };
            if let Some(result) = result {
                if result.is_err() {
                    self.exit = None;
                    app.focus_window(window);
                }
                viewer.finish_export(result);
            }
        }
        if let Some(exit) = self.exit {
            if !self.viewer.as_ref().is_some_and(Viewer::is_saving) {
                self.exit = None;
                match exit {
                    Exit::CloseViewer => app.close_window(window),
                    Exit::Quit => app.quit(),
                }
            }
            return;
        }
        #[cfg(all(windows, feature = "sdl3"))]
        if let Some(action) = self.viewer.as_mut().and_then(Viewer::take_playback_action) {
            match action {
                glint_ui::PlaybackAction::Pause => self.playback.set_paused(true),
                glint_ui::PlaybackAction::Resume => self.playback.set_paused(false),
                glint_ui::PlaybackAction::Seek(position) => {
                    if let Err(error) = self.playback.seek(position)
                        && let Some(viewer) = &mut self.viewer
                    {
                        viewer.finish_video(Err(error));
                    }
                }
                glint_ui::PlaybackAction::Replay(path) if matches!(request, Command::Idle) => {
                    request = Command::Image(ImageRequest::Open(path));
                }
                glint_ui::PlaybackAction::Replay(_) => {}
            }
        }
        if matches!(request, Command::Pick | Command::Paste | Command::Image(_)) {
            if viewer_open
                && matches!(
                    request,
                    Command::Pick | Command::Paste | Command::Image(ImageRequest::Open(_))
                )
            {
                app.focus_window(window);
            }
            let viewer = self.viewer.get_or_insert_with(|| {
                let mut viewer = Viewer::new(self.panel.icon().cloned());
                if cfg!(all(windows, feature = "sdl3")) {
                    viewer.enable_video();
                }
                viewer
            });
            match request {
                #[cfg(all(windows, feature = "sdl3"))]
                Command::Image(ImageRequest::Open(path)) if is_video(&path) => {
                    self.loader.cancel();
                    self.surface.clear_video();
                    viewer.loading(&ImageRequest::Open(path.clone()));
                    viewer.opening_video();
                    if let Err(error) = self.playback.open(path, app.waker()) {
                        viewer.finish_video(Err(error));
                    }
                }
                Command::Image(job) => {
                    #[cfg(all(windows, feature = "sdl3"))]
                    {
                        self.playback.cancel();
                        self.surface.clear_video();
                    }
                    viewer.loading(&job);
                    if let Err(error) =
                        self.loader
                            .request(&mut self.tasks, job, viewer.canvas_size(), app.waker())
                    {
                        viewer.finish(Err(error));
                    }
                }
                Command::Pick => viewer.pick_image(),
                Command::Paste => viewer.paste(),
                _ => unreachable!(),
            }
            if !viewer_open {
                let mut options = self
                    .panel
                    .options()
                    .size(960, 680)
                    .decorations(false)
                    .min_size(360, 260)
                    .app_id(APP_ID);
                if let Ok(false) = glint_platform::animations_enabled()
                    .inspect_err(|e| eprintln!("Glint motion preference: {e}"))
                {
                    glint_ui::motion::reduce_motion(&mut options);
                }
                app.open_window(window, options);
            }
        } else if matches!(request, Command::Preferences)
            || app.reopened()
            || (self.tray.is_none() && app.windows().is_empty())
        {
            let capture = glint_platform::screen_capture_supported()
                .inspect_err(|e| eprintln!("Glint capture: {e}"));
            self.panel.set_capture_support(capture.ok());
            app.open_window(Window::MAIN, self.panel.options().app_id(APP_ID));
        }
        if let Some((path, size, image)) = self.loader.take_preview()
            && let Some(viewer) = &mut self.viewer
            && !viewer.showing_video()
        {
            viewer.preview(path, size, self.surface.render_prepared(image));
        }
        if let Some(result) = self.loader.take_result()
            && let Some(viewer) = &mut self.viewer
        {
            viewer.finish(result);
        }
        #[cfg(all(windows, feature = "sdl3"))]
        if let Some(viewer) = &mut self.viewer
            && let Some((delivery, path)) = self.playback.take()
        {
            let uploaded = delivery.frame.map_or(Ok(()), |frame| {
                let position = frame.position();
                self.surface
                    .present_video(frame, &mut self.tasks, app.waker())?;
                viewer.video_frame(path, position);
                Ok(())
            });
            if let Some(result) = uploaded.err().map(Err).or(delivery.finished) {
                self.playback.cancel();
                viewer.finish_video(result);
            }
        }
        if let Some(viewer) = &mut self.viewer
            && let Err(error) = self.surface.update(viewer, &mut self.tasks, || app.waker())
        {
            eprintln!("Glint display: {error}");
        }
    }
}

#[cfg(all(windows, feature = "sdl3"))]
fn is_video(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        glint_media::video::EXTENSIONS
            .iter()
            .any(|hint| ext.eq_ignore_ascii_case(hint))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_forwarded_paths_in_the_sending_directory() {
        let cwd = Path::new("photos");
        let Command::Image(ImageRequest::Open(path)) = command(Some(OsStr::new("a b.png")), cwd)
        else {
            panic!()
        };
        assert_eq!(path, cwd.join("a b.png"));
        assert!(matches!(
            command(Some(OsStr::new("--show")), cwd),
            Command::Preferences
        ));
        assert!(matches!(
            command(Some(OsStr::new("--open")), cwd),
            Command::Pick
        ));
    }
    #[test]
    fn embedded_icon_decodes_for_the_tray() {
        let icon = cpui::Bitmap::from_png(super::ICON).unwrap();
        assert_eq!(icon.size(), (64, 64));
    }
}
