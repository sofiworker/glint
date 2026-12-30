//! Native capture and media APIs. Platform handles stay private to the backend.

#[cfg(all(feature = "sdl3", windows))]
mod surface;
#[cfg(all(feature = "sdl3", windows))]
pub use surface::blit_opaque;
#[cfg(all(feature = "sdl3", windows))]
mod sdl_presenter;
#[cfg(all(feature = "sdl3", windows))]
pub use sdl_presenter::SdlPresenter;

/// # Errors
/// Returns unsupported until SDL presentation is available on the host.
#[cfg(all(feature = "sdl3", not(windows)))]
pub fn blit_opaque(
    _source: &glint_media::PixelFrame,
    _region: glint_core::image::CropRect,
    _cancelled: &dyn Fn() -> bool,
) -> std::io::Result<glint_media::PixelFrame> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{animations_enabled, save_png_copy, screen_capture_supported};
#[cfg(all(windows, feature = "sdl3"))]
pub use windows::{decode_system_video, decode_system_video_from};

/// # Errors
/// Returns an unsupported result until native PNG export is available.
#[cfg(not(windows))]
pub fn save_png_copy(
    _path: &std::path::Path,
    _image: &glint_media::PixelFrame,
) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// # Errors
/// Returns an unsupported result until the system motion preference is available.
#[cfg(not(windows))]
pub fn animations_enabled() -> std::io::Result<bool> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

/// Checks whether the current platform supports screen capture.
///
/// # Errors
///
/// Returns [`std::io::ErrorKind::Unsupported`] when the platform has no capture backend.
#[cfg(not(windows))]
pub fn screen_capture_supported() -> std::io::Result<bool> {
    Err(std::io::ErrorKind::Unsupported.into())
}
