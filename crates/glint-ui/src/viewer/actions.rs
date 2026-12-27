//! Image commands shared by the toolbar, menu and keyboard.

use super::*;
use cpui::Side;

#[derive(Clone, Copy)]
pub(super) enum Action {
    Browse(Browse),
    Rotate(QuarterTurn),
    Flip(Flip),
    Info,
    Copy,
    Paste,
    Open,
    Save,
}

impl Action {
    pub(super) fn shortcut(ui: &Ui<'_>, file: bool) -> Option<Self> {
        if ui.shortcut_pressed(Shortcut::command('i')) {
            Some(Self::Info)
        } else if ui.shortcut_pressed(Shortcut::command('h').shift()) {
            Some(Self::Flip(Flip::Horizontal))
        } else if ui.shortcut_pressed(Shortcut::command('v').shift()) {
            Some(Self::Flip(Flip::Vertical))
        } else if ui.shortcut_pressed(Shortcut::command('s')) {
            Some(Self::Save)
        } else if ui.shortcut_pressed(Shortcut::command('v')) {
            Some(Self::Paste)
        } else if ui.shortcut_pressed(Shortcut::command('c')) {
            Some(Self::Copy)
        } else if ui.shortcut_pressed(Shortcut::command('r').shift()) {
            Some(Self::Rotate(QuarterTurn::Left))
        } else if ui.shortcut_pressed(Shortcut::command('r')) {
            Some(Self::Rotate(QuarterTurn::Right))
        } else if file && !ui.input().shift && ui.key_pressed(Key::Left) {
            Some(Self::Browse(Browse::Previous))
        } else if file && !ui.input().shift && ui.key_pressed(Key::Right) {
            Some(Self::Browse(Browse::Next))
        } else {
            None
        }
    }

    pub(super) fn request(
        self,
        ui: &mut Ui<'_>,
        photo: Option<&Photo>,
        steps: i32,
    ) -> Option<ImageRequest> {
        Some(match self {
            Self::Open | Self::Save | Self::Info => return None,
            Self::Browse(direction) => {
                let delta = if direction == Browse::Next { 1 } else { -1 };
                ImageRequest::Browse(
                    photo?.file.as_ref()?.path.clone(),
                    steps.saturating_add(delta),
                )
            }
            Self::Rotate(turn) => ImageRequest::Rotate(Arc::clone(&photo?.image), turn),
            Self::Flip(direction) => ImageRequest::Flip(Arc::clone(&photo?.image), direction),
            Self::Copy => ImageRequest::Copy(Arc::clone(&photo?.image)),
            Self::Paste => match ui.clipboard_image() {
                Some(image) => ImageRequest::Paste(image),
                None => {
                    ui.toast(t!("clipboard-empty")).warning();
                    return None;
                }
            },
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Bar {
    Wide,
    Narrow,
    Fullscreen,
}

pub(super) fn commands(
    ui: &mut Ui<'_>,
    bar: Bar,
    busy: bool,
    saving: bool,
    action: &mut Option<Action>,
    menu_open: &mut bool,
) {
    let items = [
        (
            Action::Save,
            t!("save-copy"),
            IconName::Save,
            busy || saving,
        ),
        (
            Action::Rotate(QuarterTurn::Left),
            t!("rotate-left"),
            IconName::RotateCcw,
            busy,
        ),
        (Action::Copy, t!("copy-image"), IconName::Copy, busy),
        (Action::Info, t!("image-info"), IconName::Info, busy),
        (Action::Paste, t!("paste-image"), IconName::Clipboard, busy),
        (
            Action::Rotate(QuarterTurn::Right),
            t!("rotate-right"),
            IconName::Redo,
            busy,
        ),
        (
            Action::Flip(Flip::Horizontal),
            t!("flip-horizontal"),
            IconName::ArrowLeftRight,
            busy,
        ),
        (
            Action::Flip(Flip::Vertical),
            t!("flip-vertical"),
            IconName::Sort,
            busy,
        ),
    ];
    let (primary, columns, side) = match bar {
        Bar::Wide => (4, 4, Side::Bottom),
        Bar::Narrow => (2, 3, Side::Bottom),
        Bar::Fullscreen => (0, 4, Side::Top),
    };
    if tool(ui, IconName::FolderOpen, &t!("open-image")) {
        *action = Some(Action::Open);
    }
    let mut button = |ui: &mut Ui<'_>, (command, label, icon, disabled): &(_, _, _, _)| {
        let clicked = ui
            .button(label)
            .icon(*icon)
            .icon_only()
            .ghost()
            .tooltip(label)
            .disabled(*disabled)
            .clicked();
        if clicked {
            *action = Some(*command);
        }
        clicked
    };
    for item in &items[..primary] {
        button(ui, item);
    }
    let trigger = ui
        .button(t!("image-actions"))
        .icon(IconName::More)
        .ghost()
        .icon_only()
        .tooltip(t!("image-actions"))
        .response();
    *menu_open = ui
        .popover(&trigger)
        .side(side)
        .align(cpui::Align::Center)
        .children(|ui| {
            ui.column().gap(6).children(|ui| {
                for row in items[primary..].chunks(columns) {
                    ui.row().gap(6).children(|ui| {
                        for item in row {
                            if button(ui, item) {
                                ui.close_popover();
                            }
                        }
                    });
                }
            });
        })
        .is_some();
}

pub(super) fn navigation(ui: &mut Ui<'_>, opacity: f32, busy: bool) -> (Option<Action>, [Rect; 2]) {
    let mut selected = None;
    let bounds = [
        (
            Browse::Previous,
            IconName::ChevronLeft,
            t!("previous-image"),
        ),
        (Browse::Next, IconName::ChevronRight, t!("next-image")),
    ]
    .map(|(side, icon, name)| {
        let button = |ui: &mut Ui<'_>| {
            if ui
                .button(&name)
                .ghost()
                .icon(icon)
                .icon_only()
                .tooltip(&name)
                .disabled(busy)
                .clicked()
            {
                selected = Some(Action::Browse(side));
            }
        };
        let row = ui.container(glass::row(opacity)).self_center().mx(12).p(2);
        let row = match side {
            Browse::Previous => row.justify_self_start(),
            Browse::Next => row.justify_self_end(),
        };
        row.children_with_response(button).1.rect()
    });
    (selected, bounds)
}
