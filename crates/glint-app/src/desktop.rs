use crate::{
    loader, recording, screenshot,
    surface::MediaSurface,
    task::{Single, Tasks},
};
use cpui::{App, AppControl, Bitmap, Frame, Options, Rect, Shortcut, Ui, Window, t};
use cpui_desktop::{
    Acquired, Event, GlobalShortcuts, SingleInstance, Tray, TrayEvent, TrayItem, TrayMenu,
};
use glint_media::PixelFrame;
use glint_ui::{ImageRequest, Panel, Viewer, i18n, screenshot::Decision};
use std::{ffi::OsStr, path::Path};

const APP_ID: &str = "io.github.sofiworker.glint";
const OPEN: &str = "open";
const IMAGE: &str = "image";
const SCREENSHOT: &str = "screenshot";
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
        shortcuts: None,
        screenshot: None,
        recording: None,
        screenshot_job: Single::default(),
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
    shortcuts: Option<GlobalShortcuts>,
    screenshot: Option<Box<screenshot::Session>>,
    recording: Option<recording::Session>,
    screenshot_job: Single<screenshot::Output>,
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
    Screenshot,
    Captured(PixelFrame),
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
        Some(arg) if arg == "--screenshot" => Command::Screenshot,
        Some(arg) if arg == "--show" => Command::Preferences,
        Some(arg) => Command::Image(ImageRequest::Open(cwd.join(arg))),
    }
}

fn localize(tray: &Tray, panel: &Panel) {
    tray.set_tooltip(&i18n::app_name());
    let mut menu = TrayMenu::new();
    if cfg!(windows) {
        menu = menu.item(TrayItem::new(SCREENSHOT, panel.screenshot_label()));
    }
    tray.set_menu(
        &menu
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

fn create_tray(
    icon: &Bitmap,
    panel: &Panel,
    app: &AppControl<'_>,
) -> Result<Tray, cpui_desktop::Error> {
    let tray = Tray::new(APP_ID, icon)?;
    tray.wake_with(app.waker());
    localize(&tray, panel);
    Ok(tray)
}

fn create_shortcut(app: &AppControl<'_>) -> Result<GlobalShortcuts, cpui_desktop::Error> {
    let shortcuts = GlobalShortcuts::new(APP_ID)?;
    let shortcut = Shortcut::new('a').alt();
    let description = t!("screenshot-image").to_string();
    shortcuts.register(shortcut, &description)?;
    shortcuts.wake_with(app.waker());
    Ok(shortcuts)
}

impl Desktop {
    fn begin_screenshot(&mut self, app: &mut AppControl<'_>) {
        if self.recording.is_some() {
            app.focus_window(recording::window());
            return;
        }
        if self.screenshot.is_some() || self.screenshot_job.is_busy() {
            return;
        }
        if self
            .viewer
            .as_ref()
            .is_some_and(Viewer::awaiting_screenshot_decision)
        {
            app.focus_window(Window::named(IMAGE));
            return;
        }
        self.panel.set_screenshot_failed(false);
        if let Err(error) =
            self.screenshot_job
                .start(&mut self.tasks, app.waker(), screenshot::freeze)
        {
            self.screenshot_failed(error, app);
        }
    }

    fn screenshot_failed(&mut self, error: std::io::Error, app: &mut AppControl<'_>) {
        eprintln!("Glint screenshot: {}", error.kind());
        self.panel.set_screenshot_failed(true);
        self.show_panel(app);
    }

    fn show_panel(&mut self, app: &mut AppControl<'_>) {
        let capture = glint_platform::screen_capture_supported()
            .inspect_err(|e| eprintln!("Glint capture: {e}"));
        self.panel.set_capture_support(capture.ok());
        app.open_window(Window::MAIN, self.panel.options().app_id(APP_ID));
    }

    fn close_selection(&mut self, app: &mut AppControl<'_>) {
        if let Some(session) = self.screenshot.take() {
            for window in session.windows() {
                app.close_window(window);
            }
        }
    }

    fn output_failed(&mut self, error: std::io::Error, app: &mut AppControl<'_>) {
        // Keep the history and immutable sources until the output succeeds. A
        // changed display topology cannot safely be reused, even for a retry.
        self.exit = None;
        if error.kind() != std::io::ErrorKind::Interrupted
            && let Some(session) = self.screenshot.as_mut()
        {
            session.retry(error.kind());
            app.waker().wake();
        } else {
            self.close_selection(app);
            self.screenshot_failed(error, app);
        }
    }

    fn update_screenshot(&mut self, app: &mut AppControl<'_>) -> Option<Command> {
        if let Some(result) = self.screenshot_job.take_result() {
            match result {
                Ok(screenshot::Output::Frozen(session)) => {
                    let title = t!("screenshot-selection").to_string();
                    for (window, options) in session.open(&title) {
                        app.open_window(window, options.app_id(APP_ID));
                    }
                    self.screenshot = Some(session);
                    app.waker().wake();
                }
                Ok(screenshot::Output::Selected(image)) => {
                    self.close_selection(app);
                    return Some(Command::Captured(image));
                }
                Ok(screenshot::Output::Record(region)) => {
                    self.close_selection(app);
                    self.recording = Some(recording::Session::new(region));
                    app.open_window(
                        recording::window(),
                        glint_ui::recording::options().app_id(APP_ID),
                    );
                }
                Ok(screenshot::Output::Published) => self.close_selection(app),
                Err(error) => self.output_failed(error, app),
            }
            return None;
        }
        if self.screenshot_job.is_busy() {
            return None;
        }
        let session = self.screenshot.as_ref()?;
        let missing = session
            .windows()
            .any(|window| !app.windows().contains(&window));
        match session.decision() {
            Some(Decision::Cancel) => self.close_selection(app),
            _ if missing => self.output_failed(std::io::ErrorKind::Interrupted.into(), app),
            Some(decision) => {
                let job = session.prepare(decision);
                if let Err(error) = self.screenshot_job.start(&mut self.tasks, app.waker(), job) {
                    self.output_failed(error, app);
                }
            }
            None => {}
        }
        None
    }
}

impl App for Desktop {
    fn close_requested(&mut self, window: Window) -> bool {
        if window == recording::window()
            && let Some(recorder) = self.recording.as_mut()
        {
            if recorder.busy() {
                recorder.stop();
                return false;
            }
            self.recording = None;
            return true;
        }
        if let Some(session) = self.screenshot.as_mut()
            && session.windows().any(|overlay| overlay == window)
        {
            if self.screenshot_job.is_busy() || session.publishing() {
                return false;
            }
            session.cancel();
            return true;
        }
        if window == Window::named(IMAGE) && self.viewer.as_ref().is_some_and(Viewer::is_saving) {
            self.exit.get_or_insert(Exit::CloseViewer);
            return false;
        }
        true
    }

    fn ui(&mut self, ui: &mut Ui<'_>) {
        if ui.window() == recording::window() {
            if let Some(recorder) = &mut self.recording {
                recorder.show(
                    ui,
                    self.viewer.is_none() && cfg!(all(windows, feature = "sdl3")),
                );
            }
            return;
        }
        if let Some(session) = self.screenshot.as_mut()
            && session.show(ui)
        {
            return;
        }
        let mut request = if ui.window() == Window::named(IMAGE) {
            self.viewer
                .as_mut()
                .and_then(|viewer| viewer.show(ui))
                .map(Command::Image)
        } else {
            if self.panel.show(ui)
                && let Some(tray) = &self.tray
            {
                localize(tray, &self.panel);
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
        if let Some(session) = &self.screenshot {
            session.paint(tag, frame, rect);
        }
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
            if cfg!(windows) {
                self.shortcuts = create_shortcut(app)
                    .inspect_err(|error| eprintln!("Glint shortcut: {error}"))
                    .ok();
                self.panel
                    .set_screenshot_shortcut_available(self.shortcuts.is_some());
            }
            self.tray = self.panel.icon().and_then(|icon| {
                create_tray(icon, &self.panel, app)
                    .inspect_err(|e| eprintln!("Glint tray: {e}"))
                    .ok()
            });
            self.panel.set_resident(self.tray.is_some());
            request = launch;
        } else if self.tray.is_none() && app.windows().is_empty() && !self.screenshot_job.is_busy()
        {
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
                TrayEvent::Menu(id) if id == SCREENSHOT => request = Command::Screenshot,
                TrayEvent::Menu(id) if id == PASTE => request = Command::Paste,
                TrayEvent::Menu(id) if id == QUIT => {
                    self.exit = Some(Exit::Quit);
                    break;
                }
                _ => {}
            }
        }
        if self.panel.take_screenshot_request() {
            request = Command::Screenshot;
        }
        for event in self.shortcuts.iter().flat_map(GlobalShortcuts::events) {
            match event {
                Event::Pressed(_) => request = Command::Screenshot,
                Event::Rejected(_) => {
                    self.panel.set_screenshot_shortcut_available(false);
                    if let Some(tray) = &self.tray {
                        localize(tray, &self.panel);
                    }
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
        if let Some(recorder) = &mut self.recording {
            if self.exit == Some(Exit::Quit) && recorder.busy() {
                recorder.stop();
            }
            if recorder.update() {
                self.exit = None;
                app.focus_window(recording::window());
            }
            if recorder.dismissed() {
                if self.viewer.is_none()
                    && let Some(path) = recorder.playback()
                {
                    request = Command::Image(ImageRequest::Open(path));
                }
                self.recording = None;
                app.close_window(recording::window());
            }
        }
        if self.exit == Some(Exit::Quit)
            && self
                .recording
                .as_ref()
                .is_some_and(recording::Session::busy)
        {
            return;
        }
        // Screenshot copies and saves are acknowledged writes. Service the result
        // before quitting, including a write confirmed in this same event batch.
        if self.exit.is_some()
            && self
                .screenshot
                .as_deref()
                .is_some_and(screenshot::Session::publishing)
        {
            self.update_screenshot(app);
            if self.screenshot_job.is_busy() {
                return;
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
        if matches!(request, Command::Screenshot) {
            self.begin_screenshot(app);
            request = Command::Idle;
        }
        if let Some(screenshot) = self.update_screenshot(app) {
            request = screenshot;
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
        if matches!(
            request,
            Command::Pick | Command::Paste | Command::Image(_) | Command::Captured(_)
        ) {
            if viewer_open
                && matches!(
                    request,
                    Command::Pick
                        | Command::Paste
                        | Command::Image(ImageRequest::Open(_))
                        | Command::Captured(_)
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
                Command::Captured(image) => {
                    // The screenshot worker already produced editable pixels. Invalidate
                    // pending file results before installing them directly in the viewer.
                    self.loader.cancel();
                    #[cfg(all(windows, feature = "sdl3"))]
                    {
                        self.playback.cancel();
                        self.surface.clear_video();
                    }
                    viewer.open_screenshot(image);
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
            self.show_panel(app);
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
        assert!(matches!(
            command(Some(OsStr::new("--screenshot")), cwd),
            Command::Screenshot
        ));
    }
    #[test]
    fn embedded_icon_decodes_for_the_tray() {
        let icon = cpui::Bitmap::from_png(super::ICON).unwrap();
        assert_eq!(icon.size(), (64, 64));
    }
}
