//! Playback controls and placement. Decoders and the SDL target stay outside the UI.

use super::*;
use std::{path::Path, time::Duration};

const VIDEO_VIEW_TAG: u32 = 0x5649_444f;

pub(super) struct Video {
    pub(super) name: String,
    path: PathBuf,
    position: Duration,
    pub(super) state: State,
}

#[derive(PartialEq, Eq)]
pub(super) enum State {
    Playing,
    Paused,
    Ended,
}

/// One explicit command for the desktop playback worker.
#[derive(Debug, PartialEq, Eq)]
pub enum PlaybackAction {
    Pause,
    Resume,
    Seek(Duration),
    Replay(PathBuf),
}

const SEEK_STEP: Duration = Duration::from_secs(1);

impl Viewer {
    /// Enables video file picker entries when the host can present video.
    pub fn enable_video(&mut self) {
        self.video_enabled = true;
    }

    pub(super) fn open_label(&self) -> String {
        if self.video_enabled {
            t!("open-media")
        } else {
            t!("open-image")
        }
        .to_string()
    }

    /// Marks the current open as a video request. Keep the previous document
    /// until a replacement frame has been presented successfully.
    pub fn opening_video(&mut self) {
        self.opening_video = true;
        self.preview = None;
        self.menu_open = false;
    }

    /// Returns whether a clip currently owns the visible canvas.
    #[must_use]
    pub fn showing_video(&self) -> bool {
        self.video.is_some()
    }

    /// Updates the controls after a successful upload on the owner thread.
    pub fn video_frame(&mut self, path: &Path, position: Duration) {
        if self.opening_video {
            self.photo = None;
            self.preview = None;
            self.loading = false;
            self.opening_video = false;
            self.toolbar = Toolbar::default();
            self.video = Some(Video {
                path: path.to_owned(),
                name: path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                position,
                state: State::Playing,
            });
        } else if let Some(clip) = &mut self.video {
            clip.position = position;
        }
        self.revision = self.revision.wrapping_add(1);
    }

    /// Keeps the final frame on screen and exposes replay. An open failure
    /// before the first frame leaves the previous image editable.
    pub fn finish_video(&mut self, result: io::Result<()>) {
        self.loading = false;
        self.opening_video = false;
        if let Some(clip) = &mut self.video {
            clip.state = State::Ended;
        }
        if let Err(error) = result {
            self.notice = Some(Notice::VideoError(error.kind()));
        }
    }

    /// Consumes a user action once, outside repeated layout passes.
    pub fn take_playback_action(&mut self) -> Option<PlaybackAction> {
        self.playback_action.take()
    }

    /// Identifies the host-painted video canvas, distinct from image paint requests.
    pub const fn video_tag() -> u32 {
        VIDEO_VIEW_TAG
    }

    /// Composites a borrowed SDL output below the controls, preserving aspect ratio.
    pub fn paint_video(&self, frame: &mut Frame<'_>, rect: Rect, size: PixelSize, rgba: &[u8]) {
        if self.video.is_none() || rect.w <= 0. || rect.h <= 0. {
            return;
        }
        let w = size.width.get();
        let h = size.height.get();
        if u64::from(w)
            .checked_mul(u64::from(h))
            .and_then(|n| n.checked_mul(4))
            != Some(rgba.len() as u64)
        {
            return;
        }
        let scale = (rect.w / w as f32).min(rect.h / h as f32);
        let (width, height) = (w as f32 * scale, h as f32 * scale);
        let bounds = ((rect.w - width) / 2., (rect.h - height) / 2., width, height);
        let (destination, _) = raster::placement(rect, bounds, frame.scale());
        frame.pixels_scaled(destination, w, h, rgba, rect);
    }

    pub(super) fn video_surface(&mut self, ui: &mut Ui<'_>) -> bool {
        let Some(clip) = &mut self.video else {
            return false;
        };
        let mut fullscreen = false;
        let mut toggle = false;
        let mut seeked = false;
        let theme = ui.theme();
        ui.stack().fill().bg(Color::hex(0x101113)).children(|ui| {
            let canvas = ui
                .custom_area(VIDEO_VIEW_TAG, Sizing::FILL, Sizing::FILL)
                .revision(self.revision)
                .track_pointer()
                .focusable()
                .aria_role(cpui::accesskit::Role::Video)
                .aria_label(&clip.name)
                .response();
            toggle = canvas.clicked() || ui.key_pressed(Key::Space);
            self.toolbar.update(ui, clip.state != State::Playing);
            self.toolbar.bounds = None;
            let opacity = self.toolbar.bar_opacity;
            if opacity == 0. {
                return;
            }
            let (_, bar) = ui
                .container(actions::panel(theme, opacity))
                .self_end()
                .justify_self_center()
                .mb(14)
                .items_center()
                .gap(6)
                .p(5)
                .px(7)
                .tabular_nums(true)
                .children_with_response(|ui| {
                    let seek_disabled = self.loading || clip.state == State::Ended;
                    if action_button(ui, IconName::Rewind, &t!("video-seek-back"), seek_disabled) {
                        seeked = true;
                        self.playback_action = Some(PlaybackAction::Seek(
                            clip.position.saturating_sub(SEEK_STEP),
                        ));
                    }
                    let (icon, label) = match clip.state {
                        State::Playing => (IconName::Pause, t!("video-pause")),
                        State::Paused => (IconName::Play, t!("video-resume")),
                        State::Ended => (IconName::RotateCcw, t!("video-replay")),
                    };
                    toggle |= action_button(ui, icon, &label, self.loading);
                    let seconds = clip.position.as_secs();
                    ui.text(format!("{:02}:{:02}", seconds / 60, seconds % 60))
                        .text_sm();
                    ui.text(t!("video-silent")).text_sm().muted();
                    if action_button(
                        ui,
                        IconName::FastForward,
                        &t!("video-seek-forward"),
                        seek_disabled,
                    ) {
                        seeked = true;
                        self.playback_action = Some(PlaybackAction::Seek(
                            clip.position.saturating_add(SEEK_STEP),
                        ));
                    }
                    divider(ui);
                    fullscreen = if self.fullscreen {
                        tool(ui, IconName::Shrink, &t!("exit-full-screen"))
                    } else {
                        tool(ui, IconName::Expand, &t!("full-screen"))
                    };
                });
            self.toolbar.bounds = Some(bar.rect());
        });
        if fullscreen || toggle {
            self.toolbar.activated(ui);
        }
        if toggle && !self.loading && self.playback_action.is_none() {
            self.playback_action = Some(match clip.state {
                State::Playing => {
                    clip.state = State::Paused;
                    PlaybackAction::Pause
                }
                State::Paused => {
                    clip.state = State::Playing;
                    PlaybackAction::Resume
                }
                State::Ended => PlaybackAction::Replay(clip.path.clone()),
            });
            ui.waker().wake();
        }
        if seeked {
            ui.waker().wake();
        }
        fullscreen
    }
}
