//! Exercise the actual file entry point, including signature detection and PNG export.
#![forbid(unsafe_code)]

use glint_core::image::{CropRect, Flip, ImageFormat, PixelSize, QuarterTurn};
use glint_media::{ColorStatus, decode_progressive, decode_with_format, encode_png};
use image::{ColorType, ImageEncoder, ImageFormat as Codec};
use std::{
    fs, io,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> (Self, fs::File) {
        static ID: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "glint-codec-{}-{}.bin",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        let file = fs::File::create_new(&path).expect("a unique codec fixture can be created");
        (Self(path), file)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_file(&self.0).expect("all fixture handles have been closed");
    }
}

#[test]
fn still_formats_open_by_content_and_render_alpha() {
    for (codec, expected) in [
        (Codec::Gif, ImageFormat::Gif),
        (Codec::WebP, ImageFormat::WebP),
        (Codec::Ico, ImageFormat::Ico),
        (Codec::Tiff, ImageFormat::Tiff),
        (Codec::Qoi, ImageFormat::Qoi),
    ] {
        let (input, mut file) = Fixture::new();
        let bytes = [255, 0, 0, 255, 0, 0, 0, 0];
        image::write_buffer_with_format(&mut file, &bytes, 2, 1, ColorType::Rgba8, codec).unwrap();
        drop(file);
        let (image, format) = decode_with_format(&input.0).unwrap();
        assert_eq!(format, expected);
        assert_eq!(image.size(), PixelSize::new(2, 1).unwrap());
        assert_eq!(image.has_transparency(), Some(true));
        assert_eq!(&image.pixels()[..4], &bytes[..4]);
    }
}

#[test]
fn png_round_trip_preserves_all_integer_layouts_across_edits() {
    for color in [
        ColorType::L8,
        ColorType::La8,
        ColorType::Rgb8,
        ColorType::Rgba8,
        ColorType::L16,
        ColorType::La16,
        ColorType::Rgb16,
        ColorType::Rgba16,
    ] {
        let (input, file) = Fixture::new();
        let bpp = usize::from(color.bytes_per_pixel());
        let bytes: Vec<_> = (1..=4 * bpp).map(|i| (i * 37) as u8).collect();
        image::codecs::png::PngEncoder::new(file)
            .write_image(&bytes, 2, 2, color.into())
            .unwrap();
        let (image, format) = decode_with_format(&input.0).unwrap();
        assert_eq!(format, ImageFormat::Png);
        assert_eq!(image.pixels(), bytes);
        assert_eq!(image.has_transparency(), Some(color.has_alpha()));
        let oriented = image
            .rotated(QuarterTurn::Right)
            .unwrap()
            .flipped(Flip::Horizontal)
            .unwrap();
        let crop = oriented
            .cropped(CropRect {
                x: 0,
                y: 1,
                size: PixelSize::new(2, 1).unwrap(),
            })
            .unwrap();
        let (copy, file) = Fixture::new();
        encode_png(file, &crop).unwrap();
        let decoded = image::ImageReader::open(&copy.0)
            .unwrap()
            .with_guessed_format()
            .unwrap()
            .decode()
            .unwrap();
        assert_eq!(decoded.color(), color);
        assert_eq!(
            decoded.as_bytes(),
            [&bytes[bpp..2 * bpp], &bytes[3 * bpp..]].concat()
        );
    }
}

#[test]
fn rgb_icc_is_converted_once_and_alpha_survives() {
    for (profile, status) in [
        (
            moxcms::ColorProfile::new_display_p3().encode().unwrap(),
            ColorStatus::ConvertedToSrgb,
        ),
        (vec![42; 256], ColorStatus::UnsupportedProfile),
    ] {
        let (input, file) = Fixture::new();
        let mut encoder = image::codecs::png::PngEncoder::new(file);
        encoder.set_icc_profile(profile).unwrap();
        let bytes = [140, 64, 32, 119];
        encoder
            .write_image(&bytes, 1, 1, ColorType::Rgba8.into())
            .unwrap();
        let (frame, _) = decode_with_format(&input.0).unwrap();
        assert_eq!(frame.color_status(), status);
        assert_eq!(frame.pixels()[3], 119);
        if status == ColorStatus::ConvertedToSrgb {
            assert!(frame.pixels()[0] > 140 && frame.pixels()[1] < 64);
        } else {
            assert_eq!(frame.pixels(), bytes);
        }
        let (copy, file) = Fixture::new();
        encode_png(file, &frame).unwrap();
        let (reopened, _) = decode_with_format(&copy.0).unwrap();
        assert_eq!(reopened.color_status(), ColorStatus::AssumedSrgb);
        assert_eq!(reopened.pixels(), frame.pixels());
    }
}

#[test]
fn jpeg_preview_precedes_full_decode_and_can_cancel_it() {
    let (input, file) = Fixture::new();
    image::codecs::jpeg::JpegEncoder::new(file)
        .write_image(&vec![127; 2000 * 2000], 2000, 2000, ColorType::L8.into())
        .unwrap();
    let published = std::cell::Cell::new(false);
    let result = decode_progressive(
        &input.0,
        PixelSize::new(300, 250),
        &|| published.get(),
        &mut |source, preview| {
            assert_eq!(source, PixelSize::new(2000, 2000).unwrap());
            assert_eq!(preview.size(), PixelSize::new(250, 250).unwrap());
            assert!(preview.is_known_opaque());
            assert_eq!(&preview.rgba8().unwrap()[..4], &[127, 127, 127, 255]);
            published.set(true);
        },
    );
    assert!(published.get());
    assert!(matches!(result, Err(e) if e.kind() == io::ErrorKind::Interrupted));
}

#[test]
fn profile_conversion_retains_16_bit_alpha_across_block_boundaries() {
    let (input, file) = Fixture::new();
    let mut encoder = image::codecs::png::PngEncoder::new(file);
    encoder
        .set_icc_profile(moxcms::ColorProfile::new_display_p3().encode().unwrap())
        .unwrap();
    let sample: Vec<_> = [36000u16, 16448, 8224, 0x1234]
        .into_iter()
        .flat_map(u16::to_ne_bytes)
        .collect();
    encoder
        .write_image(&sample.repeat(4097), 4097, 1, ColorType::Rgba16.into())
        .unwrap();
    let (image, _) = decode_with_format(&input.0).unwrap();
    assert_eq!(image.color_status(), ColorStatus::ConvertedToSrgb);
    assert_eq!(image.pixel_format(), "RGBA16");
    for pixel in image.pixels().as_chunks::<8>().0 {
        assert!(u16::from_ne_bytes([pixel[0], pixel[1]]) > 36000);
        assert_eq!(&pixel[6..], &sample[6..]);
    }
}

#[test]
fn oversized_and_truncated_inputs_fail_before_publication() {
    use io::Write;
    // QOI stores dimensions in the header, which lets us exercise bounds without a huge fixture.
    for (width, height, huge) in [(8193u32, 8192u32, true), (4, 4, false)] {
        let (input, mut file) = Fixture::new();
        file.write_all(b"qoif").unwrap();
        file.write_all(&width.to_be_bytes()).unwrap();
        file.write_all(&height.to_be_bytes()).unwrap();
        file.write_all(&[3, 0]).unwrap();
        drop(file);
        let error = decode_with_format(&input.0).err().unwrap();
        assert_eq!(
            error.kind(),
            if huge {
                io::ErrorKind::FileTooLarge
            } else {
                io::ErrorKind::InvalidData
            }
        );
    }
}

#[test]
fn export_reports_failure_while_writing_the_end_marker() {
    let (source, _) = decode_with_format(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/orientation-1.jpg"),
    )
    .unwrap();
    let mut png = Vec::new();
    encode_png(&mut png, &source).unwrap();
    let mut short = vec![0; png.len() - 1];
    assert!(encode_png(short.as_mut_slice(), &source).is_err());
}
