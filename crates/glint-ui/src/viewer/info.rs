//! The CPUI sheet only reads the snapshot that arrived with the image.

use super::{ImageFormat, Photo};
use cpui::{Ui, t};
use glint_media::ColorStatus;
use std::fmt::Display;

pub(super) const KEY: &str = "image-info";

pub(super) fn show(ui: &mut Ui<'_>, photo: &Photo) {
    ui.sheet(KEY)
        .title(t!("image-info"))
        .size(344)
        .children(|ui| {
            ui.scroll().fill().gap(14).children(|ui| {
                let size = photo.image.size();
                ui.row().w_fill().gap(10).items_center().children(|ui| {
                    if let Some(format) = photo.source_format {
                        ui.badge(match format {
                            ImageFormat::Jpeg => "JPEG",
                            ImageFormat::Bmp => "BMP",
                            ImageFormat::Gif => "GIF",
                            ImageFormat::WebP => "WebP",
                            ImageFormat::Tiff => "TIFF",
                            ImageFormat::Ico => "ICO",
                            ImageFormat::Qoi => "QOI",
                            ImageFormat::Png => "PNG",
                        });
                    }
                    ui.text(&photo.name).w_fill().font_medium().selectable();
                });
                ui.separator();
                detail(
                    ui,
                    t!("image-dimensions"),
                    format_args!("{} × {} px", size.width, size.height),
                );
                detail(ui, t!("image-pixel-format"), photo.image.pixel_format());
                detail(
                    ui,
                    t!("image-color"),
                    match photo.image.color_status() {
                        ColorStatus::AssumedSrgb => t!("image-srgb-assumed"),
                        ColorStatus::ConvertedToSrgb => t!("image-srgb-converted"),
                        ColorStatus::UnsupportedProfile => t!("image-icc-unsupported"),
                    },
                );
                if let Some(transparent) = photo.image.has_transparency() {
                    detail(
                        ui,
                        t!("image-transparency"),
                        if transparent {
                            t!("image-transparent")
                        } else {
                            t!("image-opaque")
                        },
                    );
                }
                detail(
                    ui,
                    t!("image-memory"),
                    byte_size(photo.image.pixels().len() as u64),
                );
                if let Some(file) = &photo.file {
                    ui.separator();
                    if let Some(bytes) = file.bytes {
                        detail(ui, t!("image-file-size"), byte_size(bytes));
                    }
                    if let Some(folder) = file
                        .path
                        .parent()
                        .filter(|path| !path.as_os_str().is_empty())
                    {
                        ui.column().w_fill().gap(4).children(|ui| {
                            ui.text(t!("image-folder")).muted();
                            ui.text(folder.display()).w_fill().text_sm().selectable();
                        });
                    }
                }
            });
            if ui.button(t!("info-done")).w_fill().clicked() {
                ui.close_dialog(KEY);
            }
        });
}

fn detail(ui: &mut Ui<'_>, label: impl Display, value: impl Display) {
    ui.flow()
        .w_fill()
        .justify_between()
        .items_center()
        .gap(6)
        .children(|ui| {
            ui.text(label).muted();
            ui.text(value).tabular_nums(true).selectable();
        });
}

fn byte_size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.1} KiB", bytes as f64 / 1024.),
        _ => format!("{:.1} MiB", bytes as f64 / 1_048_576.),
    }
}
