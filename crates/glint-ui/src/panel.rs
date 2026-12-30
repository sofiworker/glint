use crate::i18n;
use cpui::{Appearance, Bitmap, Color, Options, Style, Theme, Ui, t};
use cpui_icons::IconName;

/// Session preferences that the application retains when the window closes.
pub struct Panel {
    icon: Option<Bitmap>,
    resident: bool,
    quit_requested: bool,
    capture: Option<bool>,
    screenshot_requested: bool,
    screenshot_shortcut_available: bool,
    screenshot_failed: bool,
    appearance: Appearance,
    language: &'static str,
}

impl Panel {
    /// Creates the panel after translations are installed. The window can open without an icon.
    pub fn new(icon: Option<Bitmap>) -> Self {
        Self {
            icon,
            resident: false,
            quit_requested: false,
            capture: None,
            screenshot_requested: false,
            screenshot_shortcut_available: false,
            screenshot_failed: false,
            appearance: Appearance::System,
            language: match cpui::i18n::language().as_deref() {
                Some("zh-CN") => "zh-CN",
                _ => "en-US",
            },
        }
    }

    /// Returns the icon shared by the window and the tray.
    pub fn icon(&self) -> Option<&Bitmap> {
        self.icon.as_ref()
    }

    /// Shows the minimize-to-tray action only when the application has a tray icon.
    pub fn set_resident(&mut self, resident: bool) {
        self.resident = resident;
    }

    /// Lets the desktop finish pending writes before honoring a quit request.
    pub fn take_quit(&mut self) -> bool {
        std::mem::take(&mut self.quit_requested)
    }

    /// Updates the capture support indicator. `None` means no query result is available.
    pub fn set_capture_support(&mut self, supported: Option<bool>) {
        self.capture = supported;
    }

    /// Sets whether the default global screenshot shortcut registered successfully.
    pub fn set_screenshot_shortcut_available(&mut self, available: bool) {
        self.screenshot_shortcut_available = available;
    }

    /// Shows the key binding in both menu and panel only when Glint owns it.
    pub fn screenshot_label(&self) -> String {
        if self.screenshot_shortcut_available {
            t!("screenshot-shortcut").to_string()
        } else {
            t!("screenshot-image").to_string()
        }
    }

    /// Shows an explicit local failure notice after an attempted capture.
    pub fn set_screenshot_failed(&mut self, failed: bool) {
        self.screenshot_failed = failed;
    }

    /// Takes a screenshot request made in the preferences panel.
    pub fn take_screenshot_request(&mut self) -> bool {
        std::mem::take(&mut self.screenshot_requested)
    }

    /// Builds window options from the current session's theme and language.
    pub fn options(&self) -> Options {
        let options = Options::new(i18n::app_name())
            .size(480, 366)
            .min_size(320, 280)
            .centered()
            .appearance(self.appearance)
            .themes(
                Theme::light().with_accent(Color::hex(0x1263ad)),
                Theme::dark().with_accent(Color::hex(0x65dcce)),
            );
        match &self.icon {
            Some(icon) => options.icon(icon.clone()),
            None => options,
        }
    }

    /// Draws the panel and returns `true` when a language change requires updating the tray labels.
    pub fn show(&mut self, ui: &mut Ui<'_>) -> bool {
        let mut changed = false;
        ui.column().fill().children(|ui| {
            ui.scroll().fill().p(24).gap(16).children(|ui| {
                ui.row().w_fill().items_center().gap(14).children(|ui| {
                    if let Some(icon) = &self.icon {
                        ui.image(icon).size(48, 48);
                    }
                    ui.column().w_fill().gap(4).children(|ui| {
                        ui.heading(i18n::app_name());
                        ui.text(if self.resident {
                            t!("resident")
                        } else {
                            t!("tray-missing")
                        })
                        .muted();
                    });
                    ui.badge(concat!("v", env!("CARGO_PKG_VERSION")));
                });
                ui.separator();
                ui.flow()
                    .w_fill()
                    .items_center()
                    .justify_between()
                    .gap(8)
                    .children(|ui| {
                        ui.text(t!("preferences")).muted();
                        if cfg!(windows)
                            && ui
                                .button(self.screenshot_label())
                                .icon(IconName::Camera)
                                .clicked()
                        {
                            self.screenshot_requested = true;
                            self.screenshot_failed = false;
                            ui.waker().wake();
                        }
                    });
                if cfg!(windows) && !self.screenshot_shortcut_available {
                    ui.text(t!("screenshot-shortcut-missing")).muted();
                }
                if self.screenshot_failed {
                    ui.text(t!("screenshot-unavailable")).muted();
                }
                setting(ui, IconName::Palette, t!("appearance"), |ui| {
                    if ui
                        .segmented(&mut self.appearance)
                        .aria_label(t!("appearance"))
                        .children(|group| {
                            group.item(Appearance::System, t!("system"));
                            group.item(Appearance::Light, t!("light"));
                            group.item(Appearance::Dark, t!("dark"));
                        })
                    {
                        ui.set_appearance(self.appearance);
                    }
                });
                setting(ui, IconName::Globe, t!("language"), |ui| {
                    changed = ui
                        .segmented(&mut self.language)
                        .aria_label(t!("language"))
                        .children(|group| {
                            group.item("zh-CN", "简体中文");
                            group.item("en-US", "English");
                        });
                    if changed {
                        ui.set_language(self.language);
                        ui.set_title(i18n::app_name());
                    }
                });
                setting(ui, IconName::Monitor, t!("capture"), |ui| {
                    ui.text(match self.capture {
                        Some(true) => t!("supported"),
                        Some(false) => t!("unsupported"),
                        None => t!("check-failed"),
                    })
                    .muted();
                });
            });
            ui.separator();
            ui.flow()
                .w_fill()
                .px(24)
                .py(14)
                .gap(10)
                .justify_end()
                .children(|ui| {
                    if ui
                        .button(t!("tray-quit"))
                        .icon(IconName::Power)
                        .ghost()
                        .clicked()
                    {
                        self.quit_requested = true;
                        ui.waker().wake();
                    }
                    if self.resident
                        && ui
                            .button(t!("return-to-tray"))
                            .icon(IconName::ChevronDown)
                            .primary()
                            .clicked()
                    {
                        ui.close_window();
                    }
                });
        });
        changed
    }
}

fn setting(
    ui: &mut Ui<'_>,
    icon: IconName,
    label: impl std::fmt::Display,
    control: impl FnOnce(&mut Ui<'_>),
) {
    let style = if ui.available_width() >= 360.0 {
        Style::row().items_center().justify_between()
    } else {
        Style::column()
    };
    ui.container(style.w_fill().gap(8)).children(|ui| {
        ui.row().items_center().gap(8).children(|ui| {
            let color = ui.theme().muted_foreground;
            ui.icon(icon).size(17).text_color(color);
            ui.text(label);
        });
        control(ui);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpui_test::{Harness, Role, Setup};

    impl cpui::App for Panel {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.show(ui);
        }
    }

    #[test]
    #[cfg(windows)]
    fn screenshot_activation_is_consumed_once_even_if_the_shortcut_is_taken() {
        let _locale = i18n::test_locale("en-US");
        let mut panel = Panel::new(None);
        panel.set_screenshot_failed(true);
        let mut harness = Harness::with(Setup::new().size(480, 366), panel);
        harness.get(
            Role::Label,
            "Could not capture the desktop. Check the display settings and try again.",
        );
        harness.click(Role::Button, "Screenshot");
        assert!(harness.app.take_screenshot_request());
        assert!(!harness.app.take_screenshot_request());
        assert!(!harness.app.screenshot_failed);
        harness.app.set_screenshot_shortcut_available(true);
        harness.resize(320, 280);
        harness.click(Role::Button, "Screenshot (Alt+A)");
        assert!(harness.app.take_screenshot_request());
        cpui::i18n::set_language("zh-CN");
        harness.resize(480, 366);
        harness.get(Role::Button, "截图 (Alt+A)");
    }

    #[test]
    fn preferences_and_exit_are_accessible_in_both_layouts() {
        let _locale = i18n::test_locale("en-US");
        let mut panel = Panel::new(None);
        panel.set_resident(true);
        panel.set_capture_support(Some(true));
        let mut harness = Harness::with(Setup::new().size(480, 366), panel);
        harness.get(Role::Button, "Back to tray");
        harness.click(Role::RadioButton, "Dark");
        assert_eq!(harness.app.appearance, Appearance::Dark);
        harness.click(Role::RadioButton, "简体中文");
        assert_eq!(harness.app.language, "zh-CN");
        harness.resize(320, 280);
        harness.get(Role::Button, "收起到托盘");
        harness.get(Role::Button, "退出");
        harness.click(Role::Button, "退出");
        assert!(harness.app.take_quit());
        assert!(!harness.app.take_quit());
        harness.app.set_resident(false);
        harness.resize(340, 320);
        assert!(harness.find(Role::Button, "收起到托盘").is_none());
        harness.get(Role::Button, "退出");
    }
}
