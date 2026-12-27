//! Native capture and media APIs. Platform handles stay private to the backend.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::screen_capture_supported;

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
