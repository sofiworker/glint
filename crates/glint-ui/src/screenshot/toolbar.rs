//! A single toolbar serves all displays. Only its owner draws the controls.

use super::{
    Decision, Selection,
    markup::{COLORS, Tool},
};
use cpui::{Color, FileDialog, FileDialogOutcome, Rect, Shortcut, Ui, t};
use cpui_icons::IconName;
use glint_core::image::DesktopRect;
use std::fmt::Display;

const SAVE_KEY: &str = "save-screenshot";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Destination {
    Png,
    Mp4,
}

pub(super) struct Toolbar {
    pub(super) bounds: Rect,
    pub(super) movable: bool,
}

pub(super) fn panel(ui: &mut Ui<'_>, bar: Rect, content: impl FnOnce(&mut Ui<'_>)) {
    let theme = ui.theme();
    ui.row()
        .absolute()
        .left(bar.x)
        .top(bar.y)
        .size(bar.w, bar.h)
        .items_center()
        .justify_center()
        .gap(3)
        .px(7)
        .rounded_lg()
        .tabular_nums(true)
        .border(1, theme.border)
        .bg(theme.background.alpha(0.97))
        .shadow(8, 2, Color::hex(0x000000).alpha(0.22))
        .children(content);
}

fn icon(ui: &mut Ui<'_>, name: impl Display, icon: IconName, active: bool, disabled: bool) -> bool {
    let button = ui
        .button(&name)
        .icon(icon)
        .icon_only()
        .tooltip(&name)
        .disabled(disabled);
    if active {
        button.primary()
    } else {
        button.ghost()
    }
    .clicked()
}

fn divider(ui: &mut Ui<'_>) {
    let color = ui.theme().border;
    ui.row().size(1, 18).mx(3).bg(color).children(|_| {});
}

impl Selection {
    pub(super) fn controls(
        &mut self,
        ui: &mut Ui<'_>,
        toolbar: Toolbar,
        area: DesktopRect,
        tag: u32,
    ) {
        let bar = toolbar.bounds;
        let size = area.size();
        let mut flip = false;
        let at_top = self.toolbar_at_top;
        let mut dimensions = |ui: &mut Ui<'_>| {
            if toolbar.movable {
                let arrow = if at_top {
                    IconName::ArrowDown
                } else {
                    IconName::ArrowUp
                };
                flip = icon(ui, t!("markup-move"), arrow, false, false);
            }
            ui.text(format_args!("{} × {} px", size.width, size.height))
                .text_sm()
                .w_fill()
                .text_align(cpui::Align::Center);
        };
        panel(ui, bar, |ui| {
            if bar.w >= 680. {
                dimensions(ui);
                divider(ui);
                self.tools(ui);
                divider(ui);
                self.history_controls(ui);
                divider(ui);
                self.actions(ui, tag, area, false);
            } else {
                ui.column().w_fill().gap(4).children(|ui| {
                    if bar.w >= 360. {
                        ui.row().w_fill().items_center().gap(3).children(|ui| {
                            dimensions(ui);
                            self.tools(ui);
                        });
                        ui.row()
                            .w_fill()
                            .items_center()
                            .justify_center()
                            .gap(3)
                            .children(|ui| {
                                self.history_controls(ui);
                                divider(ui);
                                self.actions(ui, tag, area, false);
                            });
                    } else {
                        ui.row()
                            .w_fill()
                            .items_center()
                            .justify_center()
                            .gap(3)
                            .children(|ui| {
                                self.actions(ui, tag, area, true);
                            });
                        ui.row()
                            .w_fill()
                            .justify_center()
                            .gap(3)
                            .children(|ui| self.tools(ui));
                        ui.row().w_fill().items_center().gap(3).children(|ui| {
                            dimensions(ui);
                            self.history_controls(ui);
                        });
                    }
                });
            }
        });
        if flip {
            self.toolbar_at_top = !self.toolbar_at_top;
            self.markup.change();
        }
    }

    fn tools(&mut self, ui: &mut Ui<'_>) {
        for (tool, symbol, name) in [
            (
                Tool::Rectangle,
                IconName::WindowMaximize,
                t!("markup-rectangle"),
            ),
            (Tool::Arrow, IconName::ArrowUpRight, t!("markup-arrow")),
            (Tool::Pen, IconName::Brush, t!("markup-pen")),
            (Tool::Text, IconName::Type, t!("markup-text")),
            (Tool::Mosaic, IconName::Modules, t!("markup-mosaic")),
        ] {
            let active = self.markup.tool == Some(tool);
            if icon(ui, name, symbol, active, false) {
                self.markup.tool = (!active).then_some(tool);
                self.markup.change();
            }
        }
    }

    fn history_controls(&mut self, ui: &mut Ui<'_>) {
        let ink = Color::hex(COLORS[self.markup.color]);
        ui.stack().size(32, 32).center().children(|ui| {
            if icon(ui, t!("markup-color"), IconName::Palette, false, false) {
                self.markup.color = (self.markup.color + 1) % COLORS.len();
                self.markup.change();
            }
            let border = ui.theme().border_strong;
            ui.row()
                .absolute()
                .left(19)
                .top(18)
                .size(11, 11)
                .rounded(6)
                .border(1, border)
                .bg(ink)
                .children(|_| {});
        });
        if icon(
            ui,
            t!("markup-undo"),
            IconName::Undo,
            false,
            self.annotations().is_empty(),
        ) {
            self.undo();
        }
        if icon(
            ui,
            t!("markup-redo"),
            IconName::Redo,
            false,
            !self.markup.history.can_redo(),
        ) {
            self.redo();
        }
    }

    fn actions(&mut self, ui: &mut Ui<'_>, tag: u32, area: DesktopRect, compact: bool) {
        let icon = |ui: &mut Ui<'_>, name, symbol: IconName, disabled: bool| {
            ui.button(&name)
                .icon(symbol)
                .icon_only()
                .when(compact, |button| button.small().w(27))
                .tooltip(&name)
                .disabled(disabled)
                .ghost()
                .clicked()
        };
        let reset = icon(
            ui,
            t!("screenshot-reset"),
            IconName::RotateCcw,
            !self.annotations().is_empty(),
        );
        let cancel = icon(ui, t!("screenshot-cancel"), IconName::Close, false);
        let save = icon(ui, t!("markup-save"), IconName::Save, false);
        let copy = icon(ui, t!("markup-copy"), IconName::Copy, false);
        let record = icon(
            ui,
            t!("record-region"),
            IconName::Video,
            self.markup.locked(),
        );
        let edit = ui
            .button(t!("screenshot-edit"))
            .icon(IconName::Check)
            .primary()
            .when(compact, |b| b.icon_only().small().w(27))
            .tooltip(t!("screenshot-edit-hint"))
            .clicked();
        if reset {
            self.markup = Default::default();
            self.area = None;
            self.preview = None;
        } else if cancel {
            self.cancel();
        } else if save {
            self.choose_save(ui, tag, Destination::Png);
        } else if copy {
            self.decision = Some(Decision::Copy(area));
        } else if record && !self.markup.locked() {
            if self
                .displays
                .iter()
                .any(|&screen| glint_media::video::recording_size(screen, area).is_ok())
            {
                self.choose_save(ui, tag, Destination::Mp4);
            } else {
                ui.toast(t!("record-size")).danger();
            }
        } else if edit {
            self.decision = Some(Decision::Edit(area));
        }
    }

    fn undo(&mut self) {
        self.markup.history.undo();
        self.markup.change();
    }

    fn redo(&mut self) {
        self.markup.history.redo();
        self.markup.change();
    }

    pub(super) fn shortcut(&mut self, ui: &mut Ui<'_>, tag: u32, area: DesktopRect) -> bool {
        if ui.shortcut_pressed(Shortcut::command('z').shift())
            || ui.shortcut_pressed(Shortcut::command('y'))
        {
            self.redo();
        } else if ui.shortcut_pressed(Shortcut::command('z')) {
            self.undo();
        } else if ui.shortcut_pressed(Shortcut::command('s')) {
            self.choose_save(ui, tag, Destination::Png);
        } else if ui.shortcut_pressed(Shortcut::command('c')) {
            self.decision = Some(Decision::Copy(area));
        } else {
            return false;
        }
        true
    }

    fn choose_save(&mut self, ui: &mut Ui<'_>, tag: u32, destination: Destination) {
        self.choosing = Some((tag, destination));
        let dialog = FileDialog::save_file();
        let dialog = match destination {
            Destination::Png => dialog
                .title(t!("markup-save").to_string())
                .file_name("Glint-screenshot.png")
                .filter("PNG", &["png"]),
            Destination::Mp4 => dialog
                .title(t!("record-save").to_string())
                .file_name("Glint-recording.mp4")
                .filter("MP4", &["mp4"]),
        };
        ui.show_file_dialog(SAVE_KEY, dialog);
    }

    pub(super) fn save_outcome(&mut self, ui: &mut Ui<'_>, tag: u32) {
        let Some((owner, destination)) = self.choosing else {
            return;
        };
        if owner != tag {
            return;
        }
        let Some(outcome) = ui.file_dialog_outcome(SAVE_KEY) else {
            return;
        };
        self.choosing = None;
        match outcome {
            FileDialogOutcome::Cancelled => (),
            FileDialogOutcome::Chosen([path]) => {
                let mut path = path.clone();
                let (extension, hint) = match destination {
                    Destination::Png => ("png", t!("save-extension")),
                    Destination::Mp4 => ("mp4", t!("record-extension")),
                };
                if path.extension().is_none() {
                    path.set_extension(extension);
                }
                if !path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
                {
                    ui.toast(hint).danger();
                } else if let Some(area) = self.area {
                    self.decision = Some(match destination {
                        Destination::Png => Decision::Save(area, path),
                        Destination::Mp4 => Decision::Record(area, path),
                    });
                }
            }
            _ => {
                ui.toast(match destination {
                    Destination::Png => t!("save-failed"),
                    Destination::Mp4 => t!("record-failed"),
                })
                .danger();
            }
        }
    }
}
