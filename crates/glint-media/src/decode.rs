//! Select the codec by signature and validate the editable frame before allocating it.

use crate::PixelFrame;
use glint_core::image::{Flip, ImageFormat, PixelSize, QuarterTurn};
use image::{ColorType, ImageDecoder, ImageError, ImageReader, Limits, metadata::Orientation};
use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::Path,
};

/// Decodes one still frame or the first frame of a sequence.
///
/// # Errors
/// Rejects unsupported data, excessive allocations, invalid images and I/O failures.
pub fn decode_with_format(path: &Path) -> io::Result<(PixelFrame, ImageFormat)> {
    decode_progressive(path, None, &|| false, &mut |_, _| {})
}

/// Publishes an optional reduced JPEG on the calling worker before the editable frame.
/// A failed preview never prevents a full decode. Cancellation is cooperative at I/O
/// and processing boundaries. A codec may finish its current in-memory operation.
///
/// # Errors
/// Returns the errors of [`decode_with_format`] or [`io::ErrorKind::Interrupted`].
pub fn decode_progressive(
    path: &Path,
    canvas: Option<PixelSize>,
    cancelled: &dyn Fn() -> bool,
    preview: &mut dyn FnMut(PixelSize, PixelFrame),
) -> io::Result<(PixelFrame, ImageFormat)> {
    check(cancelled)?;
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // Some decoders buffer the entire encoded input before honoring image limits.
    if metadata.len() > PixelFrame::MAX_BYTES as u64 {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let result = decode(&file, metadata.len(), canvas, cancelled, preview);
    check(cancelled)?;
    result
}

fn check(cancelled: &dyn Fn() -> bool) -> io::Result<()> {
    if cancelled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(())
}

// Bound reads even if another process appends to the file during decoding.
struct Input<'a> {
    file: &'a File,
    remaining: u64,
    length: u64,
    cancelled: &'a dyn Fn() -> bool,
}

impl Read for Input<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if (self.cancelled)() {
            // read_exact would retry Interrupted forever. Translate at the outer boundary.
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        let n = buf.len().min(self.remaining as usize);
        let count = self.file.read(&mut buf[..n])?;
        self.remaining -= count as u64;
        Ok(count)
    }
}

impl Seek for Input<'_> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let offset = self.file.seek(pos)?;
        self.remaining = self.length.saturating_sub(offset);
        Ok(offset)
    }
}

fn decode(
    mut file: &File,
    length: u64,
    canvas: Option<PixelSize>,
    cancelled: &dyn Fn() -> bool,
    preview: &mut dyn FnMut(PixelSize, PixelFrame),
) -> io::Result<(PixelFrame, ImageFormat)> {
    let input = || {
        BufReader::new(Input {
            file,
            remaining: length,
            length,
            cancelled,
        })
    };
    let mut reader = ImageReader::new(input()).with_guessed_format()?;
    use image::ImageFormat as Codec;
    let format = match reader.format() {
        Some(Codec::Png) => ImageFormat::Png,
        Some(Codec::Jpeg) => ImageFormat::Jpeg,
        Some(Codec::Bmp) => ImageFormat::Bmp,
        Some(Codec::Gif) => ImageFormat::Gif,
        Some(Codec::WebP) => ImageFormat::WebP,
        Some(Codec::Tiff) => ImageFormat::Tiff,
        Some(Codec::Ico) => ImageFormat::Ico,
        Some(Codec::Qoi) => ImageFormat::Qoi,
        _ => return Err(io::ErrorKind::Unsupported.into()),
    };
    let mut limits = Limits::default();
    limits.max_alloc = Some(PixelFrame::MAX_BYTES as u64);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(codec_error)?;
    let (width, height) = decoder.dimensions();
    let size = PixelSize::new(width, height).ok_or(io::ErrorKind::InvalidData)?;
    let color = decoder.color_type();
    if !matches!(
        color,
        ColorType::L8
            | ColorType::La8
            | ColorType::Rgb8
            | ColorType::Rgba8
            | ColorType::L16
            | ColorType::La16
            | ColorType::Rgb16
            | ColorType::Rgba16
    ) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    if PixelFrame::byte_len(size, color)? as u64 != decoder.total_bytes() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let orientation = decoder.orientation().map_err(codec_error)?;
    let profile = decoder.icc_profile().map_err(codec_error)?;
    check(cancelled)?;
    if format == ImageFormat::Jpeg
        && orientation == Orientation::NoTransforms
        && profile.is_none()
        && let Some(canvas) = canvas
        && let Some(target) = preview_size(size, canvas)
    {
        // Reuse the same handle so a renamed or replaced path cannot change the preview.
        let position = file.stream_position()?;
        file.rewind()?;
        let reduced = jpeg_preview(input(), target, cancelled);
        file.seek(SeekFrom::Start(position))?;
        check(cancelled)?;
        if let Some(frame) = reduced {
            preview(size, frame);
        }
    }
    check(cancelled)?;
    let mut frame = PixelFrame::blank(size, color)?;
    decoder
        .read_image(frame.pixels_mut())
        .map_err(codec_error)?;
    check(cancelled)?;
    if let Some(profile) = profile {
        frame.apply_profile(&profile, cancelled)?;
    }
    let mut frame = oriented(frame, orientation)?;
    frame.refresh_opacity();
    Ok((frame, format))
}

fn codec_error(error: ImageError) -> io::Error {
    match error {
        ImageError::IoError(e) => e,
        ImageError::Limits(_) => io::Error::new(io::ErrorKind::FileTooLarge, error),
        ImageError::Unsupported(_) => io::Error::new(io::ErrorKind::Unsupported, error),
        _ => io::Error::new(io::ErrorKind::InvalidData, error),
    }
}

fn oriented(mut frame: PixelFrame, orientation: Orientation) -> io::Result<PixelFrame> {
    use Orientation::*;
    // The decoder still owns this allocation. Only axis swaps need a second frame.
    match orientation {
        NoTransforms => {}
        FlipHorizontal => frame.mirror_in_place(Flip::Horizontal),
        FlipVertical => frame.mirror_in_place(Flip::Vertical),
        Rotate180 => {
            frame.mirror_in_place(Flip::Horizontal);
            frame.mirror_in_place(Flip::Vertical);
        }
        Rotate90 | Rotate90FlipH => frame = frame.rotated(QuarterTurn::Right)?,
        Rotate270 | Rotate270FlipH => frame = frame.rotated(QuarterTurn::Left)?,
    }
    if matches!(orientation, Rotate90FlipH | Rotate270FlipH) {
        frame.mirror_in_place(Flip::Horizontal);
    }
    Ok(frame)
}

fn preview_size(size: PixelSize, canvas: PixelSize) -> Option<PixelSize> {
    let (w, h) = (f64::from(size.width.get()), f64::from(size.height.get()));
    let scale = (f64::from(canvas.width.get()) / w).min(f64::from(canvas.height.get()) / h);
    if scale > 0.5 || w * h < 4_000_000. {
        return None;
    }
    PixelSize::new(
        (w * scale).round().max(1.) as u32,
        (h * scale).round().max(1.) as u32,
    )
}

fn jpeg_preview(
    reader: impl Read,
    target: PixelSize,
    cancelled: &dyn Fn() -> bool,
) -> Option<PixelFrame> {
    use jpeg_decoder::{Decoder, PixelFormat};
    let mut decoder = Decoder::new(reader);
    decoder.set_max_decoding_buffer_size(PixelFrame::MAX_BYTES / 4);
    let (w, h) = decoder
        .scale(
            target.width.get().try_into().ok()?,
            target.height.get().try_into().ok()?,
        )
        .ok()?;
    let size = PixelSize::new(w.into(), h.into())?;
    let color = match decoder.info()?.pixel_format {
        PixelFormat::RGB24 => ColorType::Rgb8,
        PixelFormat::L8 => ColorType::L8,
        _ => return None,
    };
    let reduced = PixelFrame::packed(size, color, decoder.decode().ok()?).ok()?;
    let mut display = reduced.display(target, cancelled).ok()?;
    display.refresh_opacity();
    Some(display)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_scanlines_roundtrip_and_support_read_cancellation() {
        use std::cell::Cell;
        let path = std::env::temp_dir().join(format!("glint-rows-{}.png", std::process::id()));
        let mut source = PixelFrame::allocate(PixelSize::new(2048, 517).unwrap()).unwrap();
        for (i, row) in source.pixels_mut().chunks_mut(2048 * 4).enumerate() {
            row.as_chunks_mut::<4>().0.fill([i as u8, 80, 40, 255]);
        }
        crate::encode_png(File::create_new(&path).unwrap(), &source).unwrap();
        let checks = Cell::new(0);
        let cancel = || {
            checks.set(checks.get() + 1);
            checks.get() >= 3
        };
        assert!(
            matches!(decode_progressive(&path, None, &cancel, &mut |_,_| panic!()), Err(e) if e.kind() == io::ErrorKind::Interrupted)
        );
        let decoded = decode_with_format(&path).unwrap().0;
        std::fs::remove_file(path).unwrap();
        assert_eq!(decoded.pixels(), source.pixels());
    }

    #[test]
    fn decodes_real_png_and_rejects_non_image() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let image = decode_with_format(&root.join("../glint-app/assets/window.png"))
            .unwrap()
            .0;
        assert_eq!(image.size(), PixelSize::new(64, 64).unwrap());
        assert_eq!(image.pixels()[3], 0);
        assert!(
            image
                .pixels()
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] == 255)
        );
        assert!(decode_with_format(&root.join("Cargo.toml")).is_err());
        assert!(decode_with_format(Path::new("bad\0name")).is_err());
    }

    #[test]
    fn decodes_padded_bottom_up_bmp_into_top_down_rgb() {
        use std::{
            fs,
            time::{SystemTime, UNIX_EPOCH},
        };

        let root = std::env::temp_dir();
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        // Deliberately use the wrong extension to exercise container detection.
        let path = root.join(format!("glint-{unique}.png"));
        let mut bytes = vec![0; 62];
        bytes[..2].copy_from_slice(b"BM");
        bytes[2..6].copy_from_slice(&62_u32.to_le_bytes());
        bytes[10..14].copy_from_slice(&54_u32.to_le_bytes());
        bytes[14..18].copy_from_slice(&40_u32.to_le_bytes());
        bytes[18..22].copy_from_slice(&1_u32.to_le_bytes());
        bytes[22..26].copy_from_slice(&2_u32.to_le_bytes());
        bytes[26..28].copy_from_slice(&1_u16.to_le_bytes());
        bytes[28..30].copy_from_slice(&24_u16.to_le_bytes());
        bytes[34..38].copy_from_slice(&8_u32.to_le_bytes());
        bytes[54..58].copy_from_slice(&[0, 0, 255, 0]);
        bytes[58..62].copy_from_slice(&[0, 255, 0, 0]);
        fs::write(&path, bytes).unwrap();
        let (image, format) = decode_with_format(&path).unwrap();
        assert_eq!(format, ImageFormat::Bmp);
        fs::remove_file(path).unwrap();
        assert_eq!(image.size(), PixelSize::new(1, 2).unwrap());
        assert_eq!(image.pixels(), [0, 255, 0, 255, 0, 0]);
    }
}
