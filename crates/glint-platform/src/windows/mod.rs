//! Native media support on Windows.

mod capture;
mod clipboard;
mod desktop_capture;
mod display;
mod export;
mod recording;
#[cfg(feature = "sdl3")]
mod video;
mod window_bounds;
#[cfg(feature = "sdl3")]
pub use video::{decode_system_video, decode_system_video_from};

pub use capture::screen_capture_supported;
pub use clipboard::copy_screenshot;
pub use desktop_capture::capture_desktop;
pub use display::{active_desktop_monitors, active_display_sources};
pub use export::save_png_copy;
pub use recording::{exclude_recording_controls, record_region};
pub use window_bounds::visible_window_bounds;

/// Reads the Windows preference for animations inside application windows.
///
/// # Errors
/// Returns the system error if Windows cannot read the preference.
pub fn animations_enabled() -> std::io::Result<bool> {
    use ::windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    let mut enabled = ::windows::core::BOOL::default();
    // SAFETY: This query writes one BOOL to the supplied pointer during the call.
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::from_mut(&mut enabled).cast()),
            Default::default(),
        )
    }
    .map_err(std::io::Error::other)?;
    Ok(enabled.as_bool())
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_system_motion_preference() {
        super::animations_enabled().unwrap();
    }
}
