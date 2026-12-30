//! Prints active desktop sources and their output targets without monitor names.

fn main() -> std::io::Result<()> {
    for (index, monitor) in glint_platform::active_desktop_monitors()?
        .iter()
        .enumerate()
    {
        println!(
            "monitor {index}: {:?}, {} DPI{}",
            monitor.bounds(),
            monitor.dpi(),
            if monitor.primary() { ", primary" } else { "" }
        );
    }
    for (index, source) in glint_platform::active_display_sources()?.iter().enumerate() {
        println!(
            "source {index}: {:?}, {} output(s)",
            source.desktop_bounds(),
            source.output_count()
        );
    }
    Ok(())
}
