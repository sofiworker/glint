//! Captures each unique active desktop source and prints metadata only.

fn main() -> std::io::Result<()> {
    let sources = glint_platform::active_display_sources()?;
    println!("unique active sources: {}", sources.len());
    for (index, source) in sources.iter().enumerate() {
        let Some(bounds) = source.desktop_bounds() else {
            println!("source {index}: no source bounds");
            continue;
        };
        let frame = glint_platform::capture_desktop(bounds)?;
        println!(
            "source {index}: {} × {}, {}, {} output(s), {} bytes",
            frame.size().width,
            frame.size().height,
            frame.pixel_format(),
            source.output_count(),
            frame.pixels().len()
        );
    }
    Ok(())
}
