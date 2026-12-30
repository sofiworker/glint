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
pub use windows::{
    animations_enabled, capture_desktop, copy_screenshot, exclude_recording_controls,
    record_region, save_png_copy, screen_capture_supported, visible_window_bounds,
};
#[cfg(all(windows, feature = "sdl3"))]
pub use windows::{decode_system_video, decode_system_video_from};

/// Commands for one acknowledged recording. Closing the sender also requests Stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordingCommand {
    Pause,
    Resume,
    Stop,
}

/// Acknowledged capture state and total active media time at the transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordingState {
    Recording(std::time::Duration),
    Paused(std::time::Duration),
}

/// A finalized silent MP4. The path can be a recovery file if publication failed.
#[derive(Debug)]
pub struct RecordingOutcome {
    /// Actual location of the finalized video.
    pub path: std::path::PathBuf,
    /// Capture stopped early, but frames before the interruption were saved.
    pub interruption: Option<std::io::Error>,
    /// The final move failed. The completed sibling remains available at `path`.
    pub publication_error: Option<std::io::Error>,
}

/// # Errors
/// Returns unsupported until native screen recording is available.
#[cfg(not(windows))]
pub fn record_region(
    _sources: &[DisplaySource],
    _bounds: glint_core::image::DesktopRect,
    _area: glint_core::image::DesktopRect,
    _path: &std::path::Path,
    _commands: &std::sync::mpsc::Receiver<RecordingCommand>,
    _notify: impl FnMut(RecordingState),
) -> std::io::Result<RecordingOutcome> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// # Errors
/// Returns unsupported until the host can exclude a control window.
#[cfg(not(windows))]
pub fn exclude_recording_controls(_window: std::num::NonZeroIsize) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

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
/// Returns unsupported on platforms without a screenshot clipboard writer.
#[cfg(not(windows))]
pub fn copy_screenshot(_image: &glint_media::PixelFrame) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// Captures one bounded desktop rectangle as a top-down RGBA8 image.
///
/// # Errors
/// Returns unsupported on platforms without a native capture backend.
#[cfg(not(windows))]
pub fn capture_desktop(
    _bounds: glint_core::image::DesktopRect,
) -> std::io::Result<glint_media::PixelFrame> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// Returns unsupported on platforms without a window geometry provider.
///
/// # Errors
/// Always returns `std::io::ErrorKind::Unsupported`.
#[cfg(not(windows))]
pub fn visible_window_bounds() -> std::io::Result<Vec<glint_core::image::DesktopRect>> {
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

/// Lists the unique desktop sources in the active display configuration.
/// Each source can feed multiple mirrored outputs. Compare snapshots only within one session.
///
/// # Examples
///
/// ```no_run
/// for source in glint_platform::active_display_sources()? {
///     println!("{:?} on {} output(s)", source.desktop_bounds(), source.output_count());
/// }
/// # Ok::<(), std::io::Error>(())
/// ```
///
/// # Errors
/// Reports unavailable backends, system query failures and inconsistent display paths.
pub fn active_display_sources() -> std::io::Result<Vec<DisplaySource>> {
    #[cfg(windows)]
    {
        windows::active_display_sources()
    }
    #[cfg(not(windows))]
    {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

// A Windows display ID is local to its adapter. Keep both halves of the LUID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct DisplayId {
    adapter: (u32, i32),
    id: u32,
}

/// One active desktop surface and the outputs that show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplaySource {
    bounds: Option<glint_core::image::DesktopRect>,
    // Preserve identities for change detection even when the screen geometry is unchanged.
    sources: Vec<DisplayId>,
    targets: Vec<DisplayId>,
}

impl DisplaySource {
    /// Returns the physical desktop area if the system supplied an active source mode.
    #[must_use]
    pub fn desktop_bounds(&self) -> Option<glint_core::image::DesktopRect> {
        self.bounds
    }

    /// Number of active outputs fed by this source, including duplicates.
    #[must_use]
    pub fn output_count(&self) -> usize {
        self.targets.len()
    }
}

/// One Windows monitor in the same enumeration order used by CPUI's locked winit backend.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DesktopMonitor {
    bounds: glint_core::image::DesktopRect,
    dpi: u32,
    primary: bool,
}

impl DesktopMonitor {
    /// Builds a monitor description when the effective DPI is nonzero.
    #[must_use]
    pub const fn new(
        bounds: glint_core::image::DesktopRect,
        dpi: u32,
        primary: bool,
    ) -> Option<Self> {
        if dpi == 0 {
            return None;
        }
        Some(Self {
            bounds,
            dpi,
            primary,
        })
    }

    /// Returns the physical monitor rectangle in signed desktop coordinates.
    #[must_use]
    pub const fn bounds(self) -> glint_core::image::DesktopRect {
        self.bounds
    }

    /// Returns effective horizontal DPI. The matching CPUI scale is dpi divided by 96.
    #[must_use]
    pub const fn dpi(self) -> u32 {
        self.dpi
    }

    /// Whether this is the monitor containing the Windows desktop origin.
    #[must_use]
    pub const fn primary(self) -> bool {
        self.primary
    }
}

/// Lists physical monitor rectangles and effective DPI without retrieving device names.
///
/// Entries use Windows monitor-enumeration order, which the locked CPUI and winit versions use
/// to build their monitor list. Consumers must compare counts before pairing this with CPUI.
///
/// # Errors
/// Returns a Windows enumeration failure or invalid monitor geometry.
#[cfg(windows)]
pub fn active_desktop_monitors() -> std::io::Result<Vec<DesktopMonitor>> {
    windows::active_desktop_monitors()
}

/// Returns unsupported where the Windows monitor backend is unavailable.
///
/// # Errors
/// Always returns `std::io::ErrorKind::Unsupported`.
#[cfg(not(windows))]
pub fn active_desktop_monitors() -> std::io::Result<Vec<DesktopMonitor>> {
    Err(std::io::ErrorKind::Unsupported.into())
}
