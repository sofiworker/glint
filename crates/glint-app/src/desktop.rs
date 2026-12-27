use cpui::{App, AppControl, Bitmap, Options, Ui, Window, t};
use cpui_desktop::{Acquired, SingleInstance, Tray, TrayEvent, TrayItem, TrayMenu};
use glint_ui::{Panel, i18n};

const APP_ID: &str = "io.github.sofiworker.glint";
const OPEN: &str = "open";
const QUIT: &str = "quit";
const ICON: &[u8] = include_bytes!("../assets/window.png");

/// Runs on the main thread. A second launch activates the existing instance unless
/// `--quit` requests shutdown. Keep a window open if the tray is unavailable so users can quit.
pub(crate) fn run() -> Result<(), Box<dyn std::error::Error>> {
    let Acquired::Held(instance) = SingleInstance::acquire(APP_ID)? else {
        return Ok(());
    };
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--quit")
    {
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
        started: false,
    };
    cpui::run_in_background(Options::new(i18n::app_name()).app_id(APP_ID), app)?;
    Ok(())
}

struct Desktop {
    instance: SingleInstance,
    tray: Option<Tray>,
    panel: Panel,
    started: bool,
}

fn localize(tray: &Tray) {
    tray.set_tooltip(&i18n::app_name());
    tray.set_menu(
        &TrayMenu::new()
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
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if self.panel.show(ui)
            && let Some(tray) = &self.tray
        {
            localize(tray);
        }
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        let mut open = app.reopened();
        if !self.started {
            self.started = true;
            self.instance.wake_with(app.waker());
            self.tray = self.panel.icon().and_then(|icon| {
                create_tray(icon, app)
                    .inspect_err(|e| eprintln!("Glint tray: {e}"))
                    .ok()
            });
            self.panel.set_resident(self.tray.is_some());
            open |= self.tray.is_none()
                || std::env::args_os()
                    .nth(1)
                    .is_some_and(|arg| arg == "--show");
        } else if self.tray.is_none() && app.windows().is_empty() {
            app.quit();
            return;
        }

        for activation in self.instance.activations() {
            if activation.args().first().is_some_and(|arg| arg == "--quit") {
                app.quit();
                return;
            }
            open = true;
        }
        for event in self.tray.iter().flat_map(Tray::events) {
            match event {
                TrayEvent::Clicked => open = true,
                TrayEvent::Menu(id) if id == OPEN => open = true,
                TrayEvent::Menu(id) if id == QUIT => {
                    app.quit();
                    return;
                }
                _ => {}
            }
        }
        if open {
            let capture = glint_platform::screen_capture_supported()
                .inspect_err(|e| eprintln!("Glint capture: {e}"));
            self.panel.set_capture_support(capture.ok());
            app.open_window(Window::MAIN, self.panel.options().app_id(APP_ID));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_icon_decodes_for_the_tray() {
        let icon = cpui::Bitmap::from_png(super::ICON).unwrap();
        assert_eq!(icon.size(), (64, 64));
    }
}
