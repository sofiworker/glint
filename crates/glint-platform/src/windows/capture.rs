use windows::Graphics::Capture::GraphicsCaptureSession;

/// Checks Windows Graphics Capture support. Permission and recording availability require separate checks.
/// Returns `Ok(false)` only when Windows explicitly reports that capture is unsupported.
///
/// # Errors
///
/// Returns an [`std::io::Error`] wrapping the original `WinRT` error if the query fails.
pub fn screen_capture_supported() -> std::io::Result<bool> {
    GraphicsCaptureSession::IsSupported().map_err(std::io::Error::other)
}
