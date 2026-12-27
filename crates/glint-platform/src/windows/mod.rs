//! Native media support on Windows.

mod capture;
mod imaging;

pub use capture::screen_capture_supported;
pub use imaging::{decode_image, decode_progressive, decode_with_format, save_png_copy};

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
