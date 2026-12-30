//! Check the complete JPEG decode, including the EXIF metadata reader.
#![forbid(unsafe_code)]

use glint_core::image::{ImageFormat, PixelSize};
use glint_media::decode_with_format;
use std::path::Path;

#[test]
fn jpeg_exif_orients_dimensions_and_all_four_corners() {
    // The 32×16 fixtures differ only in EXIF tag 274. Their quadrants have gray
    // levels 32, 96, 160 and 224 in reading order, centered in four 64-level bins.
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for (orientation, width, height, expected) in [
        (1, 32, 16, [0, 1, 2, 3]),
        (2, 32, 16, [1, 0, 3, 2]),
        (3, 32, 16, [3, 2, 1, 0]),
        (4, 32, 16, [2, 3, 0, 1]),
        (5, 16, 32, [0, 2, 1, 3]),
        (6, 16, 32, [2, 0, 3, 1]),
        (7, 16, 32, [3, 1, 2, 0]),
        (8, 16, 32, [1, 3, 0, 2]),
    ] {
        let path = fixtures.join(format!("orientation-{orientation}.jpg"));
        let (image, format) = decode_with_format(&path).unwrap();
        assert_eq!(format, ImageFormat::Jpeg);
        assert_eq!(
            image.size(),
            PixelSize::new(width, height).unwrap(),
            "EXIF orientation {orientation}"
        );
        assert_eq!(image.pixel_format(), "Gray8");
        let pixels = image.pixels();
        let w = width as usize;
        let corners = [0, w - 1, pixels.len() - w, pixels.len() - 1];
        let actual = corners.map(|i| pixels[i] / 64);
        assert_eq!(actual, expected, "EXIF orientation {orientation}");
    }
}
