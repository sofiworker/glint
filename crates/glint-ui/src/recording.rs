//! Floating controls for one fixed desktop region.

use cpui::{Color, Key, Options, Ui, t};
use cpui_icons::IconName;
use glint_core::image::PixelSize;
use std::{path::Path, time::Duration};

/// The application owns worker acknowledgements and computes active time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ready,
    Starting,
    Pausing,
    Active(Duration),
    Paused(Duration),
    Stopping,
    Saved,
    Recovered,
    Interrupted,
    Failed,
    ExclusionFailed,
}

/// One user command. Closing the window during capture also requests Stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Start,
    Pause,
    Resume,
    Stop,
    Play,
    Close,
}

/// The bar stays available while other windows have focus.
#[must_use]
pub fn options() -> Options {
    Options::new(t!("record-title").to_string())
        .size(464, 68)
        .centered()
        .always_on_top(true)
        .decorations(false)
        .resizable(false)
}

/// Draws a draggable status panel. File paths appear only on local controls.
/// Play is offered only when opening the clip cannot replace another document.
pub fn show(
    ui: &mut Ui<'_>,
    status: Status,
    size: PixelSize,
    path: &Path,
    can_play: bool,
) -> Option<Action> {
    let mut action = None;
    let border = ui.theme().border;
    let active = matches!(status, Status::Active(_));
    let color = if active {
        Color::hex(0xe33e45)
    } else {
        ui.theme().accent
    };
    if active {
        ui.request_repaint_after(Duration::from_millis(500));
    }
    ui.row()
        .fill()
        .items_center()
        .drag_window()
        .gap(8)
        .px(12)
        .border(1, border)
        .bg_surface()
        .children(|ui| {
            ui.icon(IconName::GripVertical).size(16);
            ui.icon(IconName::Video).size(22).text_color(color);
            ui.column().w_fill().gap(3).children(|ui| {
                let title = match status {
                    Status::Ready => t!("record-ready"),
                    Status::Starting => t!("record-starting"),
                    Status::Pausing => t!("record-pausing"),
                    Status::Active(_) => t!("record-active"),
                    Status::Paused(_) => t!("record-paused"),
                    Status::Stopping => t!("record-stopping"),
                    Status::Saved => t!("record-done"),
                    Status::Recovered => t!("record-recovered"),
                    Status::Interrupted => t!("record-short"),
                    Status::Failed => t!("record-failed"),
                    Status::ExclusionFailed => t!("record-affinity"),
                };
                if let Status::Active(time) | Status::Paused(time) = status {
                    let seconds = time.as_secs();
                    ui.text(format_args!(
                        "{title}   {:02}:{:02}:{:02}",
                        seconds / 3600,
                        seconds / 60 % 60,
                        seconds % 60
                    ))
                    .tabular_nums(true)
                    .font_medium();
                } else {
                    ui.text(title).font_medium().line_clamp(2);
                }
                if !matches!(status, Status::Failed | Status::ExclusionFailed) {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    ui.text(format_args!(
                        "{} × {}   ·   {name}",
                        size.width, size.height
                    ))
                    .w_fill()
                    .text_sm()
                    .muted()
                    .truncate()
                    .tooltip(path.display());
                }
            });
            match status {
                Status::Ready => {
                    if ui.button(t!("record-cancel")).ghost().clicked()
                        || ui.key_pressed(Key::Escape)
                    {
                        action = Some(Action::Close);
                    }
                    if ui
                        .button(t!("record-start"))
                        .icon(IconName::Video)
                        .primary()
                        .clicked()
                    {
                        action = Some(Action::Start);
                    }
                }
                Status::Starting | Status::Pausing | Status::Paused(_) | Status::Active(_) => {
                    if active
                        && ui
                            .button(t!("record-pause"))
                            .icon(IconName::Pause)
                            .clicked()
                    {
                        action = Some(Action::Pause);
                    }
                    if matches!(status, Status::Paused(_))
                        && ui
                            .button(t!("record-resume"))
                            .icon(IconName::Play)
                            .clicked()
                    {
                        action = Some(Action::Resume);
                    }
                    if ui
                        .button(t!("record-stop"))
                        .icon(IconName::Stop)
                        .primary()
                        .clicked()
                    {
                        action = Some(Action::Stop);
                    }
                }
                Status::Stopping => {
                    ui.spinner();
                }
                _ => {
                    if can_play
                        && matches!(
                            status,
                            Status::Saved | Status::Recovered | Status::Interrupted
                        )
                        && ui
                            .button(t!("record-open"))
                            .icon(IconName::Play)
                            .primary()
                            .clicked()
                    {
                        action = Some(Action::Play);
                    }
                    if ui
                        .button(t!("record-close"))
                        .icon(IconName::Close)
                        .ghost()
                        .clicked()
                        || ui.key_pressed(Key::Escape)
                    {
                        action = Some(Action::Close);
                    }
                }
            }
        });
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpui_test::{Harness, Role, Setup};

    struct Bar {
        status: Status,
        action: Option<Action>,
        play: bool,
    }

    impl cpui::App for Bar {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            if let Some(action) = show(
                ui,
                self.status,
                PixelSize::new(1920, 1080).unwrap(),
                Path::new("Glint-part-01234567-0123-0123-0123-0123456789AB.mp4"),
                self.play,
            ) {
                self.action = Some(action);
            }
        }
    }

    #[test]
    fn commands_follow_acknowledgements_and_playback_never_replaces_an_open_image() {
        let _locale = crate::i18n::test_locale("en-US");
        let mut h = Harness::with(
            Setup::new()
                .size(464, 68)
                .scale(1.25)
                .theme(cpui::Theme::dark()),
            Bar {
                status: Status::Ready,
                action: None,
                play: false,
            },
        );
        let elapsed = Duration::from_secs(3723);
        for (status, label, expected) in [
            (Status::Ready, "Start", Action::Start),
            (Status::Active(elapsed), "Pause", Action::Pause),
            (Status::Paused(elapsed), "Resume", Action::Resume),
            (Status::Active(elapsed), "Stop", Action::Stop),
            (Status::Saved, "Close", Action::Close),
        ] {
            h.app.status = status;
            h.frame();
            h.settle();
            assert!(h.find(Role::Button, "Play").is_none());
            let bar = h.get(Role::Button, label).rect();
            assert!(bar.x >= 0. && bar.right() <= 464. && bar.bottom() <= 68.);
            h.click(Role::Button, label);
            assert_eq!(h.app.action.take(), Some(expected));
        }
        h.app.status = Status::Stopping;
        h.frame();
        assert!(h.find(Role::Button, "Close").is_none());
        h.app.status = Status::Recovered;
        h.app.play = true;
        h.frame();
        h.settle();
        h.click(Role::Button, "Play");
        assert_eq!(h.app.action, Some(Action::Play));
    }

    #[test]
    fn chinese_recording_bar_keeps_stop_reachable_and_escape_cancels_setup() {
        let _locale = crate::i18n::test_locale("zh-CN");
        let mut h = Harness::with(
            Setup::new().size(464, 68).scale(1.5),
            Bar {
                status: Status::Ready,
                action: None,
                play: false,
            },
        );
        h.get(Role::Button, "开始录制");
        h.key(Key::Escape);
        assert_eq!(h.app.action.take(), Some(Action::Close));
        h.app.status = Status::Paused(Duration::from_secs(65));
        h.frame();
        h.settle();
        h.get(Role::Label, "已暂停   00:01:05");
        h.get(Role::Button, "继续");
        h.click(Role::Button, "停止");
        assert_eq!(h.app.action, Some(Action::Stop));
    }
}
