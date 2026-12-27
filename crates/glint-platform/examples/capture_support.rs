//! Checks system support without requesting permission or starting a capture session.

fn main() -> std::io::Result<()> {
    let supported = glint_platform::screen_capture_supported()?;
    println!("Screen capture supported: {supported}");
    Ok(())
}
