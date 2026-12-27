//! Native capture and media APIs. Platform handles stay private to the backend.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{
    animations_enabled, decode_image, decode_progressive, decode_with_format, save_png_copy,
    screen_capture_supported,
};

/// # Errors
/// Returns an unsupported result until the native image backend is available.
#[cfg(not(windows))]
pub fn decode_with_format(
    _path: &std::path::Path,
) -> std::io::Result<(glint_core::image::RgbaImage, glint_core::image::ImageFormat)> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// # Errors
/// Returns an unsupported result until native PNG export is available.
#[cfg(not(windows))]
pub fn save_png_copy(
    _path: &std::path::Path,
    _image: &glint_core::image::RgbaImage,
) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// # Errors
/// Returns an unsupported result until the system motion preference is available.
#[cfg(not(windows))]
pub fn animations_enabled() -> std::io::Result<bool> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// # Errors
/// Returns an unsupported result until the native image backend is available.
#[cfg(not(windows))]
pub fn decode_image(_path: &std::path::Path) -> std::io::Result<glint_core::image::RgbaImage> {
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

/// # Errors
/// Returns an unsupported result until native progressive decoding is available.
#[cfg(not(windows))]
pub fn decode_progressive(
    _path: &std::path::Path,
    _canvas: Option<glint_core::image::PixelSize>,
    _cancelled: &dyn Fn() -> bool,
    _preview: &mut dyn FnMut(glint_core::image::PixelSize, glint_core::image::RgbaImage),
) -> std::io::Result<(glint_core::image::RgbaImage, glint_core::image::ImageFormat)> {
    Err(std::io::ErrorKind::Unsupported.into())
}
