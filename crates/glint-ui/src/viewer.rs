//! One media canvas with window-local image and playback controls.

use crate::{
    i18n,
    motion::{Toolbar, Zoom},
};
use cpui::{
    Bitmap, Color, CursorIcon, FileDialog, FileDialogOutcome, Frame, Key, Rect, Shortcut, Sizing,
    Ui, t,
};
use cpui_icons::IconName;
use glint_core::{
    image::{CropRect, Flip, ImageFormat, PixelSize, QuarterTurn},
    viewport::Layout,
};
use glint_media::PixelFrame;
use std::{io, path::PathBuf, sync::Arc};

/// Direction in the current file's directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Browse {
    Previous,
    Next,
}

/// An explicit viewer action. Only the worker performs file I/O or transforms pixels.
pub enum ImageRequest {
    Open(PathBuf),
    /// Signed steps from the last fully loaded file. Zero cancels a pending move.
    Browse(PathBuf, i32),
    Paste(cpui::ClipboardImage),
    Copy(Arc<PixelFrame>),
    Rotate(Arc<PixelFrame>, QuarterTurn),
    Crop(Arc<PixelFrame>, CropRect),
    Flip(Arc<PixelFrame>, Flip),
}

/// File details captured by the decoding worker. File size can be unavailable.
pub struct ImageFile {
    pub path: PathBuf,
    pub format: ImageFormat,
    pub bytes: Option<u64>,
}

/// Completed worker output. A pasted image has no directory to browse.
pub enum ImageResult {
    Opened(Option<ImageFile>, PixelFrame),
    Rotated(PixelFrame),
    Cropped(PixelFrame),
    Flipped(PixelFrame),
    CopyReady(cpui::ClipboardImage),
    NoNeighbor,
    Unchanged,
}

mod actions;
mod crop;
mod export;
mod info;
mod raster;
mod video;
use actions::{Action, Bar};
use export::Export;
use raster::Raster;
pub use raster::Resize;
pub use video::PlaybackAction;

const IMAGE_VIEW_TAG: u32 = 0x474c_4e54;
const REPLACE_SCREENSHOT: &str = "replace-with-screenshot";

fn modal_open(ui: &Ui<'_>) -> bool {
    [info::KEY, REPLACE_SCREENSHOT]
        .into_iter()
        .any(|key| ui.is_dialog_open(key) || ui.dialog_dismissed(key))
}

struct Photo {
    name: String,
    source_format: Option<ImageFormat>,
    file: Option<ImageFile>,
    image: Arc<PixelFrame>,
    unsaved: bool,
    source_size: PixelSize,
    zoom: Zoom,
    raster: Raster,
    drag: Option<(f32, f32)>,
}

enum Notice {
    Error(io::ErrorKind),
    VideoError(io::ErrorKind),
    NoNeighbor,
    CopyReady(cpui::ClipboardImage),
}

/// State owned only while the independent viewer window is open.
#[derive(Default)]
pub struct Viewer {
    icon: Option<Bitmap>,
    toolbar: Toolbar,
    crop: Option<crop::Crop>,
    checker: Option<(Color, Color)>,
    photo: Option<Photo>,
    preview: Option<Photo>,
    pending_screenshot: Option<PixelFrame>,
    video_enabled: bool,
    video: Option<video::Video>,
    opening_video: bool,
    playback_action: Option<PlaybackAction>,
    canvas_size: Option<PixelSize>,
    prepare_native: bool,
    loading: bool,
    steps: i32,
    export: Export,
    notice: Option<Notice>,
    action: Option<Action>,
    menu_open: bool,
    reveal: bool,
    opacity: f32,
    fullscreen: bool,
    revision: u64,
}

impl Viewer {
    /// Creates a viewer using the application icon in its draggable title bar.
    pub fn new(icon: Option<Bitmap>) -> Self {
        Self {
            icon,
            ..Self::default()
        }
    }

    /// The custom drawing tag, so the shared application renderer ignores preferences windows.
    pub const fn paint_tag() -> u32 {
        IMAGE_VIEW_TAG
    }

    /// Requests a native file dialog on the next viewer frame.
    pub fn pick_image(&mut self) {
        self.action = Some(Action::Open);
    }

    /// Requests an explicit paste from the tray or another window.
    pub fn paste(&mut self) {
        self.action = Some(Action::Paste);
    }

    /// Keeps the previous image visible while its replacement is decoded.
    pub fn loading(&mut self, request: &ImageRequest) {
        self.pending_screenshot = None;
        self.opening_video = false;
        self.playback_action = None;
        if let Some(clip) = &mut self.video {
            clip.state = video::State::Ended;
        }
        if let Some(photo) = &mut self.photo {
            // A pending view cannot be submitted during navigation. Allow the
            // same region to be requested again if the new image fails.
            photo.raster.cancel_request();
        }
        if self.crop.take().is_some() {
            self.revision = self.revision.wrapping_add(1);
        }
        self.steps = match request {
            ImageRequest::Browse(_, steps) => *steps,
            _ => 0,
        };
        self.loading = true;
        self.notice = None;
    }

    /// Measured physical canvas or a first-frame estimate before CPUI lays out the window.
    pub fn canvas_size(&self) -> Option<PixelSize> {
        self.canvas_size.or_else(|| PixelSize::new(960, 640))
    }

    /// Displays provisional pixels without changing the editable photo or the navigation origin.
    pub fn preview(&mut self, path: PathBuf, source_size: PixelSize, image: PixelFrame) {
        if !self.loading {
            return;
        }
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.preview = Some(Photo {
            name,
            unsaved: false,
            source_format: Some(ImageFormat::Jpeg),
            file: Some(ImageFile {
                path,
                format: ImageFormat::Jpeg,
                bytes: None,
            }),
            source_size,
            image: Arc::new(image),
            zoom: Zoom::default(),
            raster: Raster::default(),
            drag: None,
        });
        self.revision = self.revision.wrapping_add(1);
    }

    /// Stages a finished screenshot for confirmation if the current image has
    /// unsaved pixels or an active crop. Otherwise installs it without a copy.
    pub fn open_screenshot(&mut self, image: PixelFrame) {
        self.steps = 0;
        if self.crop.is_some() || self.photo.as_ref().is_some_and(|photo| photo.unsaved) {
            // The host cancelled the previous load before handing over this frame.
            self.loading = false;
            self.opening_video = false;
            self.preview = None;
            self.action = None;
            self.menu_open = false;
            self.pending_screenshot = Some(image);
            self.revision = self.revision.wrapping_add(1);
            return;
        }
        self.install_screenshot(image);
    }

    /// Another capture must wait until the current replacement decision is resolved.
    #[must_use]
    pub fn awaiting_screenshot_decision(&self) -> bool {
        self.pending_screenshot.is_some()
    }

    fn install_screenshot(&mut self, image: PixelFrame) {
        self.install(
            Ok(ImageResult::Opened(None, image)),
            Some(t!("screenshot-image").to_string()),
        );
    }

    fn confirm_screenshot(&mut self, ui: &mut Ui<'_>) {
        if self.pending_screenshot.is_none() {
            if ui.is_dialog_open(REPLACE_SCREENSHOT) {
                ui.close_dialog(REPLACE_SCREENSHOT);
            }
            return;
        }
        if ui.is_dialog_open(info::KEY) {
            ui.close_dialog(info::KEY);
        }
        if !ui.is_dialog_open(REPLACE_SCREENSHOT) && !ui.dialog_dismissed(REPLACE_SCREENSHOT) {
            ui.open_dialog(REPLACE_SCREENSHOT);
        }
        let replace = ui
            .alert_dialog(REPLACE_SCREENSHOT, t!("screenshot-replace-title"))
            .description(t!("screenshot-replace-detail"))
            .cancel(t!("screenshot-keep"))
            .confirm(t!("screenshot-replace"))
            .danger()
            .confirmed();
        if replace && let Some(image) = self.pending_screenshot.take() {
            self.install_screenshot(image);
            ui.request_repaint();
        } else if ui.dialog_dismissed(REPLACE_SCREENSHOT) {
            self.pending_screenshot = None;
        }
    }

    /// Installs a worker result. Failures preserve the image and the directory cursor.
    pub fn finish(&mut self, result: io::Result<ImageResult>) {
        self.install(result, None);
    }

    fn install(&mut self, result: io::Result<ImageResult>, screenshot_name: Option<String>) {
        let browsing = std::mem::take(&mut self.steps) != 0;
        self.loading = false;
        self.opening_video = false;
        let preview = self.preview.take();
        if preview.is_some() {
            self.revision = self.revision.wrapping_add(1);
        }
        match result {
            Ok(ImageResult::Opened(file, image)) => {
                self.video = None;
                self.playback_action = None;
                self.reveal = self.photo.is_some() && !browsing && preview.is_none();
                let (name, source_format) = if let Some(name) = screenshot_name {
                    (name, None)
                } else {
                    let format = file.as_ref().map_or(ImageFormat::Png, |file| file.format);
                    let name = file
                        .as_ref()
                        .and_then(|f| f.path.file_name())
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| t!("clipboard-image").to_string());
                    (name, Some(format))
                };
                let preview = preview.filter(|p| {
                    p.file
                        .as_ref()
                        .zip(file.as_ref())
                        .is_some_and(|(a, b)| a.path == b.path)
                        && p.source_size == image.size()
                });
                let zoom = preview.as_ref().map(|p| p.zoom).unwrap_or_default();
                let mut raster = Raster::default();
                raster.pixels = preview.and_then(|p| Arc::into_inner(p.image));
                self.photo = Some(Photo {
                    source_size: image.size(),
                    unsaved: file.is_none(),
                    name,
                    source_format,
                    file,
                    image: Arc::new(image),
                    zoom,
                    raster,
                    drag: None,
                });
            }
            Ok(ImageResult::Rotated(image) | ImageResult::Cropped(image)) => {
                if let Some(photo) = &mut self.photo {
                    photo.unsaved = true;
                    photo.source_size = image.size();
                    photo.image = Arc::new(image);
                    photo.raster = Raster::default();
                    photo.zoom = Zoom::default();
                    photo.drag = None;
                }
            }
            Ok(ImageResult::Flipped(image)) => {
                if let Some(photo) = &mut self.photo {
                    photo.unsaved = true;
                    photo.source_size = image.size();
                    photo.image = Arc::new(image);
                    photo.raster = Raster::default();
                    photo.drag = None;
                }
            }
            Ok(ImageResult::CopyReady(image)) => {
                self.notice = Some(Notice::CopyReady(image));
                return;
            }
            Ok(ImageResult::Unchanged) => return,
            Ok(ImageResult::NoNeighbor) => {
                self.notice = Some(Notice::NoNeighbor);
                return;
            }
            Err(error) => {
                self.notice = Some(Notice::Error(error.kind()));
                return;
            }
        }
        if !browsing {
            self.toolbar = Toolbar::default();
        }
        self.crop = None;
        self.menu_open = false;
        self.revision = self.revision.wrapping_add(1);
        self.notice = None;
    }

    /// Draws the viewer and returns at most one worker request per interaction.
    pub fn show(&mut self, ui: &mut Ui<'_>) -> Option<ImageRequest> {
        self.export_feedback(ui);
        match self.notice.take() {
            Some(Notice::CopyReady(image)) => ui.copy_image(image),
            Some(Notice::NoNeighbor) => {
                ui.toast(t!("no-neighbor"));
            }
            Some(Notice::Error(kind)) => {
                let message = if kind == io::ErrorKind::FileTooLarge {
                    t!("image-large")
                } else {
                    t!("image-failed")
                };
                ui.toast(message).danger();
            }
            Some(Notice::VideoError(kind)) => {
                ui.toast(if kind == io::ErrorKind::FileTooLarge {
                    t!("video-large")
                } else {
                    t!("video-failed")
                })
                .danger();
            }
            None => {}
        }
        if self.video.is_some() && ui.is_dialog_open(info::KEY) {
            ui.close_dialog(info::KEY);
        }
        let modal = self.awaiting_screenshot_decision() || modal_open(ui);
        let cropping = self.crop.is_some();
        let viewing = !modal && !self.menu_open && !cropping;
        if viewing {
            let file = self
                .photo
                .as_ref()
                .is_some_and(|photo| photo.file.is_some());
            self.action = self.action.or_else(|| {
                Action::shortcut(ui, file).filter(|action| {
                    (self.video.is_none() || matches!(action, Action::Paste))
                        && (!self.loading
                            || (self.steps != 0 && matches!(action, Action::Browse(_))))
                })
            });
        }
        let mut toggle_fullscreen = !modal && ui.key_pressed(Key::F11);
        if viewing && ui.key_pressed(Key::Escape) {
            if self.fullscreen {
                toggle_fullscreen = true;
            } else {
                ui.request_close();
            }
        }
        if !modal && !cropping && ui.shortcut_pressed(Shortcut::command('o')) {
            self.pick_image();
        }
        ui.column().fill().children(|ui| {
            if !self.fullscreen {
                self.title_bar(ui);
            } else if let Some(clip) = &self.video {
                ui.set_title(format_args!("{} — {}", clip.name, i18n::app_name()));
            } else if let Some(photo) = self.preview.as_ref().or(self.photo.as_ref()) {
                ui.set_title(format_args!("{} — {}", photo.name, i18n::app_name()));
            }
            if self.video.is_some() {
                toggle_fullscreen |= self.video_surface(ui);
            } else if self.photo.is_some() || self.preview.is_some() {
                toggle_fullscreen |= self.surface(ui);
            } else {
                self.empty(ui);
            }
        });
        if toggle_fullscreen {
            self.menu_open = false;
            self.fullscreen = !self.fullscreen;
            ui.set_fullscreen(self.fullscreen);
        }
        match self.action {
            Some(Action::Crop) => {
                self.action = None;
                if let Some(photo) = &mut self.photo {
                    photo.drag = None;
                    self.crop = Some(crop::Crop::new(photo.source_size));
                }
            }
            Some(Action::ApplyCrop(_) | Action::CancelCrop) => {
                self.crop = None;
                self.toolbar = Toolbar::default();
            }
            Some(Action::Info) => {
                self.action = None;
                if self.photo.is_some() {
                    ui.open_dialog(info::KEY);
                }
            }
            _ => {}
        }
        if cropping != self.crop.is_some() {
            self.menu_open = false;
            self.revision = self.revision.wrapping_add(1);
            ui.request_repaint();
        }
        if let Some(photo) = &self.photo {
            info::show(ui, photo);
        }
        self.confirm_screenshot(ui);
        if matches!(self.action, Some(Action::Save)) {
            self.action = None;
            self.choose_export(ui);
        } else if matches!(self.action, Some(Action::Open)) {
            self.action = None;
            let mut dialog = FileDialog::open_file().title(self.open_label());
            if self.video_enabled {
                let extensions: Vec<_> = glint_media::EXTENSIONS
                    .iter()
                    .chain(glint_media::video::EXTENSIONS)
                    .copied()
                    .collect();
                dialog = dialog
                    .filter(t!("media-files").to_string(), &extensions)
                    .filter(
                        t!("video-files").to_string(),
                        glint_media::video::EXTENSIONS,
                    );
            }
            ui.show_file_dialog(
                "image",
                dialog.filter(t!("image-files").to_string(), glint_media::EXTENSIONS),
            );
        }
        match ui.file_dialog_outcome("image") {
            Some(FileDialogOutcome::Chosen(paths)) => {
                paths.first().cloned().map(ImageRequest::Open)
            }
            Some(FileDialogOutcome::Unavailable) => {
                ui.toast(t!("picker-failed")).danger();
                None
            }
            _ => self
                .action
                .take()
                .and_then(|action| action.request(ui, self.photo.as_ref(), self.steps)),
        }
    }

    fn title_bar(&mut self, ui: &mut Ui<'_>) {
        let wide = ui.window_size().0 >= 560.;
        let saving = self.is_saving();
        ui.row()
            .w_fill()
            .min_h(40)
            .pl(6)
            .pr(6)
            .gap(8)
            .items_center()
            .drag_window()
            .children(|ui| {
                if let Some(clip) = &self.video {
                    ui.set_title(format_args!("{} — {}", clip.name, i18n::app_name()));
                    if tool(ui, IconName::FolderOpen, &t!("open-media")) {
                        self.action = Some(Action::Open);
                    }
                    ui.text(&clip.name).w_fill().truncate().text_sm();
                    if self.loading {
                        ui.spinner();
                    }
                } else if let Some(photo) = self.preview.as_ref().or(self.photo.as_ref()) {
                    ui.set_title(format_args!("{} — {}", photo.name, i18n::app_name()));
                    if self.crop.is_some() {
                        ui.row().w(100).pl(8).gap(8).items_center().children(|ui| {
                            ui.icon(IconName::Crop).size(16);
                            ui.text(t!("crop-image")).text_sm().font_medium();
                        });
                    } else {
                        // Balance the info button and divider beside the window controls.
                        ui.row()
                            .gap(2)
                            .pr(if wide { 21 } else { 0 })
                            .items_center()
                            .children(|ui| {
                                let bar = if wide { Bar::Wide } else { Bar::Narrow };
                                actions::commands(
                                    ui,
                                    bar,
                                    self.video_enabled,
                                    self.loading,
                                    saving,
                                    &mut self.action,
                                    &mut self.menu_open,
                                );
                            });
                    }
                    ui.text(&photo.name)
                        .w_fill()
                        .truncate()
                        .text_sm()
                        .text_align(cpui::Align::Center);
                    if wide && ((self.loading && self.steps == 0) || saving) {
                        ui.spinner();
                    }
                    if wide && self.crop.is_none() {
                        if action_button(ui, IconName::Info, &t!("image-info"), self.loading) {
                            self.action = Some(Action::Info);
                        }
                        divider(ui);
                    }
                } else {
                    if let Some(icon) = &self.icon {
                        ui.image(icon).size(20, 20);
                    }
                    let title = self.open_label();
                    ui.set_title(format_args!("{} — {}", title, i18n::app_name()));
                    ui.text(title).w_fill().truncate();
                }
                ui.row().gap(2).children(|ui| {
                    if tool(ui, IconName::Minus, &t!("viewer-minimize")) {
                        ui.minimize_window();
                    }
                    let maximized = ui.window_maximized();
                    let resize = if maximized {
                        tool(ui, IconName::WindowRestore, &t!("viewer-restore"))
                    } else {
                        tool(ui, IconName::WindowMaximize, &t!("viewer-maximize"))
                    };
                    if resize {
                        ui.set_window_maximized(!maximized);
                    }
                    if tool(ui, IconName::Close, &t!("viewer-close")) {
                        ui.request_close();
                    }
                });
            });
    }

    fn empty(&mut self, ui: &mut Ui<'_>) {
        ui.column()
            .fill()
            .bg_muted()
            .center()
            .gap(12)
            .children(|ui| {
                if self.loading {
                    ui.spinner();
                    ui.text(if self.opening_video {
                        t!("video-loading")
                    } else {
                        t!("image-loading")
                    })
                    .muted();
                } else {
                    let accent = ui.theme().accent;
                    ui.icon(IconName::Image).size(40).text_color(accent);
                    ui.heading(if self.video_enabled {
                        t!("media-drop")
                    } else {
                        t!("image-drop")
                    });
                    ui.text("PNG · JPEG · BMP · GIF · WebP · TIFF · ICO · QOI")
                        .muted();
                    if self.video_enabled {
                        ui.text("MP4 · MOV · MKV · WebM · AVI · OGV · WMV").muted();
                    }
                    if ui
                        .button(self.open_label())
                        .icon(IconName::FolderOpen)
                        .primary()
                        .clicked()
                    {
                        self.pick_image();
                    }
                    if ui
                        .button(t!("paste-image"))
                        .icon(IconName::Clipboard)
                        .ghost()
                        .clicked()
                    {
                        self.paste();
                    }
                }
            });
    }

    fn surface(&mut self, ui: &mut Ui<'_>) -> bool {
        let saving = self.is_saving();
        let Some(photo) = self.preview.as_mut().or(self.photo.as_mut()) else {
            return false;
        };
        let before = photo.zoom;
        let mut toggle = false;
        let theme = ui.theme();
        let colors = (theme.surface, theme.border);
        if self.checker != Some(colors) {
            self.checker = Some(colors);
            self.revision = self.revision.wrapping_add(1);
        }
        let opacity = crate::motion::reveal(ui, std::mem::take(&mut self.reveal));
        if self.opacity != opacity {
            self.opacity = opacity;
            self.revision = self.revision.wrapping_add(1);
        }
        let canvas = Color::hex(0x191c20);
        ui.stack().fill().bg(canvas).children(|ui| {
            if let Some(crop) = &mut self.crop {
                self.action = crop
                    .show(ui, photo, &mut self.revision, self.prepare_native)
                    .or(self.action);
                return;
            }
            let layout = photo.canvas(
                ui,
                self.revision,
                &mut self.canvas_size,
                self.prepare_native,
            );
            // Replacing the empty view can leave a zero-sized canvas for one frame.
            let Some((layout, target)) = layout else {
                if ui.window_size().0 > 0. && ui.window_size().1 > 45. {
                    ui.request_repaint();
                }
                return;
            };
            if ((self.loading && self.steps == 0) || saving) && self.fullscreen {
                ui.row()
                    .self_start()
                    .justify_self_center()
                    .mt(16)
                    .p(8)
                    .rounded_lg()
                    .bg_surface()
                    .children(|ui| {
                        ui.spinner();
                        ui.text(if saving {
                            t!("saving-copy")
                        } else {
                            t!("image-loading")
                        });
                    });
            }
            self.toolbar.update(ui, self.fullscreen && self.menu_open);
            let opacity = self.toolbar.bar_opacity;
            let arrows = self.toolbar.arrow_opacity;
            self.toolbar.arrows = None;
            self.toolbar.bounds = None;
            if photo.file.is_some() && arrows > 0. {
                let (action, bounds) =
                    actions::navigation(ui, arrows, self.loading && self.steps == 0);
                self.toolbar.arrows = Some(bounds);
                self.action = action.or(self.action);
            }
            if opacity == 0. {
                return;
            }
            let before_controls = photo.zoom;
            let (_, bar) = ui
                .container(actions::panel(theme, opacity))
                .self_end()
                .justify_self_center()
                .mb(14)
                .items_center()
                .gap(2)
                .p(5)
                .px(7)
                .tabular_nums(true)
                .children_with_response(|ui| {
                    actions::edits(ui, self.loading, &mut self.action);
                    divider(ui);
                    photo.zoom_controls(ui, layout, target);
                    divider(ui);
                    if tool(ui, IconName::FloatingWindow, &t!("fit-image")) {
                        photo.zoom.fit(layout);
                    }
                    toggle = if self.fullscreen {
                        tool(ui, IconName::Shrink, &t!("exit-full-screen"))
                    } else {
                        tool(ui, IconName::Expand, &t!("full-screen"))
                    };
                    if self.fullscreen {
                        actions::commands(
                            ui,
                            Bar::Fullscreen,
                            self.video_enabled,
                            self.loading,
                            saving,
                            &mut self.action,
                            &mut self.menu_open,
                        );
                    }
                });
            self.toolbar.bounds = Some(bar.rect());
            if toggle || photo.zoom != before_controls {
                self.toolbar.activated(ui);
            }
        });
        if before != photo.zoom {
            self.revision = self.revision.wrapping_add(1);
            ui.request_repaint();
        }
        toggle
    }

    /// Clips scaling to the visible canvas without copying the source into a second bitmap.
    pub fn paint(&self, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        if tag != IMAGE_VIEW_TAG || rect.w <= 0. || rect.h <= 0. {
            return;
        }
        let Some(photo) = self.preview.as_ref().or(self.photo.as_ref()) else {
            return;
        };
        let dpi = frame.scale();
        let placement = if let Some(crop) = &self.crop {
            crop.placement(rect, dpi)
        } else {
            photo
                .zoom
                .shown()
                .layout(photo.source_size, (rect.w, rect.h), dpi)
                .map(|layout| raster::placement(rect, layout.bounds, dpi))
        };
        let Some((image, extent)) = placement else {
            return;
        };
        if !photo.image.is_known_opaque()
            && let Some(colors) = self.checker
        {
            frame.checker(image, 10., colors, rect);
        }
        let Some(view) = photo.prepared_view(extent, image, rect) else {
            // The worker has not delivered the first display raster yet.
            return;
        };
        view.paint(frame, rect, self.opacity);
        if let Some(crop) = &self.crop {
            crop.paint(frame, image);
        }
    }
}

fn divider(ui: &mut Ui<'_>) {
    let color = ui.theme().border;
    ui.row().size(1, 18).mx(3).bg(color).children(|_| {});
}

fn tool(ui: &mut Ui<'_>, icon: IconName, label: &impl std::fmt::Display) -> bool {
    action_button(ui, icon, label, false)
}

fn action_button(
    ui: &mut Ui<'_>,
    icon: IconName,
    label: &impl std::fmt::Display,
    disabled: bool,
) -> bool {
    ui.button(label)
        .icon(icon)
        .icon_only()
        .ghost()
        .tooltip(label)
        .disabled(disabled)
        .clicked()
}

impl Photo {
    fn canvas(
        &mut self,
        ui: &mut Ui<'_>,
        revision: u64,
        canvas_size: &mut Option<PixelSize>,
        prepare_native: bool,
    ) -> Option<(Layout, f32)> {
        let canvas = ui
            .custom_area(IMAGE_VIEW_TAG, Sizing::FILL, Sizing::FILL)
            .revision(revision)
            .track_pointer()
            .focusable()
            .aria_role(cpui::accesskit::Role::Image)
            .aria_label(&self.name)
            .response();
        let rect = canvas.rect();
        let (layout, target) = self.zoom.frame(ui, self.source_size, (rect.w, rect.h))?;
        let scale = ui.scale_factor();
        *canvas_size = PixelSize::new(
            (rect.w * scale).round() as u32,
            (rect.h * scale).round() as u32,
        );
        if self.source_size == self.image.size() && self.zoom.shown() == self.zoom.target() {
            let (image, target) = raster::placement(rect, layout.bounds, scale);
            self.raster
                .schedule(ui, target, &self.image, image, rect, prepare_native);
        }
        if modal_open(ui) {
            self.drag = None;
            return Some((layout, target));
        }
        let input = ui.input();
        if let Some((x, y)) = input.pointer {
            let point = (x - rect.x, y - rect.y);
            if canvas.hovered() && input.scroll != 0.0 {
                let zoom = target * (-input.scroll / 240.).exp2();
                self.zoom.at(layout, zoom, point);
            } else if canvas.double_clicked() {
                if self.zoom.target().is_fit() {
                    self.zoom.at(layout, 1., point);
                } else {
                    self.zoom.fit(layout);
                }
            } else if (canvas.pressed() || (input.released && self.drag.is_some()))
                && let Some((last_x, last_y)) = self.drag.replace(point)
                && !self.zoom.shown().is_fit()
                && (last_x, last_y) != point
            {
                self.zoom
                    .snap(layout.pan(point.0 - last_x, point.1 - last_y));
            }
        }
        if !input.down || input.cancel {
            self.drag = None;
        }
        if canvas.hovered() && !self.zoom.target().is_fit() {
            ui.set_cursor(if self.drag.is_some() {
                CursorIcon::Grabbing
            } else {
                CursorIcon::Grab
            });
        }
        if let Some(pinch) = ui.pinch_on(&canvas) {
            self.zoom
                .snap(layout.zoom_at(layout.zoom * pinch.factor, pinch.center));
        }
        if !self.zoom.target().is_fit() {
            for (key, dx, dy) in [
                (Key::Left, 48., 0.),
                (Key::Right, -48., 0.),
                (Key::Up, 0., 48.),
                (Key::Down, 0., -48.),
            ] {
                if dx != 0. && self.file.is_some() && !ui.input().shift {
                    continue;
                }
                if ui.key_pressed(key) {
                    self.zoom.snap(layout.pan(dx, dy));
                }
            }
        }
        let center = layout.center();
        if ui.shortcut_pressed(Shortcut::command('-')) {
            self.zoom.at(layout, target / 1.25, center);
        } else if ui.shortcut_pressed(Shortcut::command('1')) {
            self.zoom.at(layout, 1., center);
        } else if ui.shortcut_pressed(Shortcut::command('='))
            || ui.shortcut_pressed(Shortcut::command('=').shift())
        {
            self.zoom.at(layout, target * 1.25, center);
        } else if ui.shortcut_pressed(Shortcut::command('0')) {
            self.zoom.fit(layout);
        }
        Some((layout, target))
    }

    fn zoom_controls(&mut self, ui: &mut Ui<'_>, layout: Layout, target: f32) {
        let center = layout.center();
        if tool(ui, IconName::Minus, &t!("zoom-out")) {
            self.zoom.at(layout, target / 1.25, center);
        }
        if ui
            .button(format!("{:.0}%", layout.zoom * 100.))
            .w(60)
            .ghost()
            .tooltip(t!("actual-size"))
            .clicked()
        {
            self.zoom.at(layout, 1., center);
        }
        if tool(ui, IconName::Plus, &t!("zoom-in")) {
            self.zoom.at(layout, target * 1.25, center);
        }
    }
}

#[cfg(test)]
mod tests;
