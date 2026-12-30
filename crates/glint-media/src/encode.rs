//! Stream the edited integer samples into a new PNG, excluding source metadata.

use crate::PixelFrame;
use image::ColorType;
use png::{BitDepth, ColorType as PngColor, Encoder};
use std::io::{self, Write};

/// Writes one PNG, including the final checksum and end marker. The caller owns
/// the destination and must flush any additional buffering before publication.
///
/// # Errors
/// Reports encoding and output errors, including failures to finish the stream.
pub fn encode_png(writer: impl Write, frame: &PixelFrame) -> io::Result<()> {
    let size = frame.size();
    let mut encoder = Encoder::new(writer, size.width.get(), size.height.get());
    let (color, depth) = match frame.color {
        ColorType::L8 => (PngColor::Grayscale, BitDepth::Eight),
        ColorType::La8 => (PngColor::GrayscaleAlpha, BitDepth::Eight),
        ColorType::Rgb8 => (PngColor::Rgb, BitDepth::Eight),
        ColorType::Rgba8 => (PngColor::Rgba, BitDepth::Eight),
        ColorType::L16 => (PngColor::Grayscale, BitDepth::Sixteen),
        ColorType::La16 => (PngColor::GrayscaleAlpha, BitDepth::Sixteen),
        ColorType::Rgb16 => (PngColor::Rgb, BitDepth::Sixteen),
        ColorType::Rgba16 => (PngColor::Rgba, BitDepth::Sixteen),
        _ => return Err(io::ErrorKind::Unsupported.into()),
    };
    encoder.set_color(color);
    encoder.set_depth(depth);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    encoder.set_compression(png::Compression::Fast);
    let mut png = encoder.write_header().map_err(io::Error::other)?;
    let mut stream = png.stream_writer().map_err(io::Error::other)?;
    if depth == BitDepth::Sixteen && cfg!(target_endian = "little") {
        let mut scratch = vec![0; 64 * 1024];
        for chunk in frame.pixels().chunks(scratch.len()) {
            let out = &mut scratch[..chunk.len()];
            for (from, to) in chunk
                .as_chunks::<2>()
                .0
                .iter()
                .zip(out.as_chunks_mut::<2>().0)
            {
                *to = u16::from_ne_bytes(*from).to_be_bytes();
            }
            stream.write_all(out)?;
        }
    } else {
        stream.write_all(frame.pixels())?;
    }
    stream.finish().map_err(io::Error::other)?;
    png.finish().map_err(io::Error::other)
}
