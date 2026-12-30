//! Keep the exact image selected when the native save dialog opened.

use super::*;

#[derive(Default)]
pub(super) enum Export {
    #[default]
    Idle,
    Choosing(Arc<PixelFrame>),
    Ready(PathBuf, Arc<PixelFrame>),
    Writing(std::sync::Weak<PixelFrame>),
    Finished(Result<(), io::ErrorKind>),
}

impl Viewer {
    pub(super) fn choose_export(&mut self, ui: &mut Ui<'_>) {
        let Some(photo) = &self.photo else { return };
        if !matches!(self.export, Export::Idle) || self.loading {
            return;
        }
        let stem = photo
            .file
            .as_ref()
            .and_then(|f| f.path.file_stem())
            .and_then(|name| name.to_str())
            .unwrap_or("Glint");
        let mut dialog = FileDialog::save_file()
            .title(t!("save-copy").to_string())
            .file_name(format!("{stem}-copy.png"))
            .filter("PNG", &["png"]);
        if let Some(parent) = photo.file.as_ref().and_then(|f| f.path.parent()) {
            dialog = dialog.directory(parent);
        }
        self.export = Export::Choosing(Arc::clone(&photo.image));
        ui.show_file_dialog("save-copy", dialog);
    }

    pub(super) fn export_feedback(&mut self, ui: &mut Ui<'_>) {
        if let Some(outcome) = ui.file_dialog_outcome("save-copy")
            && matches!(self.export, Export::Choosing(_))
        {
            self.export.chosen(outcome);
            if self.is_saving() {
                ui.waker().wake();
            }
        }
        if let Export::Finished(outcome) = self.export {
            self.export = Export::Idle;
            match outcome {
                Ok(()) => {
                    ui.toast(t!("copy-saved")).success();
                }
                Err(kind) => {
                    let message = match kind {
                        io::ErrorKind::AlreadyExists => t!("save-conflict"),
                        io::ErrorKind::InvalidInput => t!("save-extension"),
                        _ => t!("save-failed"),
                    };
                    ui.toast(message).danger();
                }
            }
        }
    }

    /// Keeps the viewer alive from destination selection through write acknowledgement.
    pub fn is_saving(&self) -> bool {
        matches!(self.export, Export::Ready(..) | Export::Writing(_))
    }

    /// Transfers a confirmed destination and its shared pixel snapshot exactly once.
    pub fn take_export(&mut self) -> Option<(PathBuf, Arc<PixelFrame>)> {
        let Export::Ready(path, image) = &mut self.export else {
            return None;
        };
        let path = std::mem::take(path);
        let image = Arc::clone(image);
        self.export = Export::Writing(Arc::downgrade(&image));
        Some((path, image))
    }

    /// Reports a completed save independently of navigation and clipboard operations.
    pub fn finish_export(&mut self, result: io::Result<()>) {
        // A late save may refer to a version from before another edit or navigation.
        if result.is_ok()
            && let Export::Writing(saved) = &self.export
            && let Some(photo) = &mut self.photo
            && saved.ptr_eq(&Arc::downgrade(&photo.image))
        {
            photo.unsaved = false;
        }
        self.export = Export::Finished(result.map_err(|error| error.kind()));
    }
}

impl Export {
    pub(super) fn chosen(&mut self, outcome: FileDialogOutcome<'_>) {
        let Self::Choosing(image) = self else { return };
        *self = match outcome {
            FileDialogOutcome::Chosen([path]) => {
                let mut path = path.clone();
                if path.extension().is_none() {
                    path.set_extension("png");
                }
                if path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
                {
                    Self::Ready(path, Arc::clone(image))
                } else {
                    Self::Finished(Err(io::ErrorKind::InvalidInput))
                }
            }
            FileDialogOutcome::Cancelled => Self::Idle,
            _ => Self::Finished(Err(io::ErrorKind::Other)),
        };
    }
}
