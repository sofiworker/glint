//! One gesture per command. Drafts belong to the overlay that received the press.

use super::{AnnotationView, contains};
use cpui::{CursorIcon, Frame, Rect, Ui, t};
use glint_core::image::{Annotation, Annotations, DesktopPoint, DesktopRect};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tool {
    Rectangle,
    Arrow,
    Pen,
    Text,
    Mosaic,
}

pub(super) const COLORS: [u32; 6] = [0xed3545, 0x1964e6, 0x07925c, 0xffb522, 0xffffff, 0x111827];

struct Drawing {
    owner: u32,
    start: DesktopPoint,
    end: DesktopPoint,
    points: Vec<DesktopPoint>,
}

impl Drawing {
    fn shape(&self, tool: Tool, ink: u32) -> Option<Annotation> {
        let (a, b) = (self.start, self.end);
        match tool {
            Tool::Rectangle => Some(Annotation::Rectangle(DesktopRect::between(a, b)?, ink)),
            // Both pointer pixels must be masked. The last pixel on a physical
            // screen cannot be reached by dragging to an exclusive end outside it.
            Tool::Mosaic => Some(Annotation::Mosaic(DesktopRect::between(
                (a.0.min(b.0), a.1.min(b.1)),
                (a.0.max(b.0).checked_add(1)?, a.1.max(b.1).checked_add(1)?),
            )?)),
            Tool::Arrow if a != b => Some(Annotation::Arrow(a, b, ink)),
            _ => None,
        }
    }
}

struct Label {
    owner: u32,
    at: DesktopPoint,
    text: String,
}

#[derive(Default)]
pub(super) struct Markup {
    pub(super) history: Annotations,
    pub(super) tool: Option<Tool>,
    pub(super) color: usize,
    drawing: Option<Drawing>,
    label: Option<Label>,
    pub(super) revision: u64,
}

impl Markup {
    pub(super) fn locked(&self) -> bool {
        self.tool.is_some() || !self.history.visible().is_empty()
    }

    pub(super) fn drawing(&self) -> bool {
        self.drawing.is_some()
    }

    pub(super) fn typing(&self) -> bool {
        self.label.is_some()
    }

    pub(super) fn change(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub(super) fn cancel_draft(&mut self) -> bool {
        if self.drawing.take().is_some() || self.label.take().is_some() {
            self.change();
            return true;
        }
        false
    }

    pub(super) fn paint(&self, frame: &mut Frame<'_>, view: AnnotationView) {
        view.paint(frame, self.history.visible());
        let ink = COLORS[self.color];
        if let Some(label) = &self.label {
            view.label(frame, label.at, &label.text, ink);
        }
        if let (Some(drawing), Some(tool)) = (&self.drawing, self.tool) {
            if tool == Tool::Pen {
                view.pen(frame, &drawing.points, ink);
            } else if let Some(mark) = drawing.shape(tool, ink) {
                view.paint(frame, &[mark]);
            }
        }
    }

    pub(super) fn pointer(
        &mut self,
        ui: &mut Ui<'_>,
        tag: u32,
        area: DesktopRect,
        point: Option<DesktopPoint>,
        hovered: bool,
        double_click: bool,
    ) -> bool {
        let Some(tool) = self.tool else {
            return double_click && hovered && point.is_some_and(|p| contains(area, p));
        };
        let input = ui.input();
        let inside = hovered && point.is_some_and(|p| contains(area, p));
        if input.pressed
            && inside
            && !input.cancel
            && self.drawing.is_none()
            && let Some(start) = point
        {
            if self.history.visible().len() == Annotations::MAX_MARKS {
                ui.toast(t!("markup-full")).danger();
                return false;
            }
            self.drawing = Some(Drawing {
                owner: tag,
                start,
                end: start,
                points: if tool == Tool::Pen {
                    vec![start]
                } else {
                    Vec::new()
                },
            });
            self.change();
        }
        if let Some(drawing) = self.drawing.as_mut().filter(|d| d.owner == tag) {
            if input.cancel || (input.released && point.is_none()) {
                self.cancel_draft();
            } else if let Some((x, y)) = point
                && (input.down || input.released)
            {
                let (left, top) = area.origin();
                let (right, bottom) = area.end();
                let inset = i32::from(tool == Tool::Mosaic);
                let next = (x.clamp(left, right - inset), y.clamp(top, bottom - inset));
                if next != drawing.end {
                    drawing.end = next;
                    if tool == Tool::Pen {
                        if drawing.points.len() == Annotations::MAX_POINTS {
                            self.cancel_draft();
                            ui.toast(t!("markup-stroke-limit")).danger();
                            return false;
                        }
                        drawing.points.push(next);
                    }
                    self.change();
                }
                if input.released
                    && let Some(drawing) = self.drawing.take()
                {
                    let ink = COLORS[self.color];
                    let mark = match tool {
                        Tool::Text => {
                            self.label = Some(Label {
                                owner: tag,
                                at: drawing.start,
                                text: String::new(),
                            });
                            None
                        }
                        Tool::Pen => Some(Annotation::Pen(drawing.points.into(), ink)),
                        _ => drawing.shape(tool, ink),
                    };
                    if let Some(mark) = mark
                        && !self.history.push(mark)
                    {
                        ui.toast(t!("markup-full")).danger();
                    }
                    self.change();
                }
            }
        }
        if inside || self.drawing.is_some() {
            ui.set_cursor(if tool == Tool::Text {
                CursorIcon::Text
            } else {
                CursorIcon::Crosshair
            });
        }
        false
    }

    // Keep the text input on the monitor where the label was placed. The toolbar
    // can be on a different screen. Frame::text previews the actual final position.
    pub(super) fn text_entry(&mut self, ui: &mut Ui<'_>, tag: u32, desktop: DesktopRect) {
        let Some(label) = self.label.as_mut().filter(|l| l.owner == tag) else {
            return;
        };
        let (w, h) = ui.window_size();
        let scale = ui.scale_factor();
        let x = label.at.0.abs_diff(desktop.origin().0) as f32 / scale;
        let y = label.at.1.abs_diff(desktop.origin().1) as f32 / scale;
        let width = (w - 16.).clamp(1., 320.);
        let top = if y >= 64. {
            y - 56.
        } else {
            (y + 32.).min(h - 48.).max(0.)
        };
        let bar = Rect::new(x.min(w - 8. - width).max(0.), top, width, 44.);
        let mut cancel = false;
        let mut accept = false;
        let mut changed = false;
        super::toolbar::panel(ui, bar, |ui| {
            let input = ui
                .text_input(&mut label.text)
                .w_fill()
                .autofocus()
                .aria_label(t!("markup-label"))
                .placeholder(t!("markup-label"))
                .max_length(Annotations::MAX_CHARS)
                .response();
            changed = input.changed();
            cancel = ui
                .button(t!("markup-discard"))
                .icon(cpui_icons::IconName::Close)
                .icon_only()
                .ghost()
                .tooltip(t!("markup-discard"))
                .clicked();
            let clicked = ui
                .button(t!("markup-add"))
                .icon(cpui_icons::IconName::Check)
                .icon_only()
                .primary()
                .tooltip(t!("markup-add"))
                .disabled(label.text.trim().is_empty())
                .clicked();
            accept = clicked || input.submitted();
        });
        if cancel {
            self.label = None;
        } else if accept && !label.text.trim().is_empty() {
            let command =
                Annotation::Label(label.at, label.text.as_str().into(), COLORS[self.color]);
            if !self.history.push(command) {
                ui.toast(t!("markup-full")).danger();
                return;
            }
            self.label = None;
        } else if !changed {
            return;
        }
        self.change();
    }
}
