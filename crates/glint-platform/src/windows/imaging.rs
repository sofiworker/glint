//! Windows Imaging Component codecs. Only pixel buffers cross threads.

mod export;
pub use export::save_png_copy;

use glint_core::image::{ImageFormat, PixelSize, RgbaImage};
use std::{io, os::windows::ffi::OsStrExt, path::Path};
use windows::Win32::{
    Foundation::GENERIC_READ,
    Graphics::Imaging::*,
    System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
        StructuredStorage::{PROPVARIANT, PropVariantClear, PropVariantToUInt16WithDefault},
    },
};
use windows::core::{PCWSTR, w};

fn wide_path(path: &Path) -> io::Result<Vec<u16>> {
    let mut name: Vec<u16> = path.as_os_str().encode_wide().collect();
    if name.is_empty() || name.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    name.push(0);
    Ok(name)
}

struct Apartment(std::marker::PhantomData<*mut ()>);

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: The non-Send guard balances a successful initialization on this thread.
        unsafe { CoUninitialize() };
    }
}

fn apartment() -> io::Result<Apartment> {
    // SAFETY: The reserved argument is null. All interfaces drop before the guard.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
        .ok()
        .map_err(io::Error::other)?;
    Ok(Apartment(std::marker::PhantomData))
}

/// Reads the first PNG, JPEG or BMP frame on a worker thread.
///
/// # Errors
/// Fails on incompatible COM apartments, invalid paths, unsupported formats,
/// invalid dimensions, oversized frames or decoder errors.
pub fn decode_image(path: &Path) -> io::Result<RgbaImage> {
    decode_with_format(path).map(|(image, _)| image)
}

/// Decodes the first frame and identifies its container regardless of file extension.
///
/// # Errors
/// Returns the same COM, path, format and size errors as [`decode_image`].
pub fn decode_with_format(path: &Path) -> io::Result<(RgbaImage, ImageFormat)> {
    decode_progressive(path, None, &|| false, &mut |_, _| {})
}

/// Decodes a full frame and optionally publishes a fitted JPEG while decoding.
/// The callback runs on the calling worker and receives oriented source dimensions.
/// Preview failure falls back to normal decoding.
///
/// # Errors
/// Returns the errors of [`decode_image`] or [`io::ErrorKind::Interrupted`] on cancellation.
pub fn decode_progressive(
    path: &Path,
    canvas: Option<PixelSize>,
    cancelled: &dyn Fn() -> bool,
    preview: &mut dyn FnMut(PixelSize, RgbaImage),
) -> io::Result<(RgbaImage, ImageFormat)> {
    let name = wide_path(path)?;
    let _apartment = apartment()?;
    // SAFETY: COM is initialized and the WIC class supplies this interface without aggregation.
    let factory: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
            .map_err(io::Error::other)?;
    // SAFETY: The path remains NUL-terminated and alive throughout the call.
    let decoder = unsafe {
        factory.CreateDecoderFromFilename(
            PCWSTR(name.as_ptr()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )
    }
    .map_err(io::Error::other)?;
    // SAFETY: The decoder is live in this apartment and owns its container metadata.
    let format = unsafe { decoder.GetContainerFormat() }.map_err(io::Error::other)?;
    let format = if format == GUID_ContainerFormatPng {
        ImageFormat::Png
    } else if format == GUID_ContainerFormatJpeg {
        ImageFormat::Jpeg
    } else if format == GUID_ContainerFormatBmp {
        ImageFormat::Bmp
    } else {
        return Err(io::ErrorKind::Unsupported.into());
    };
    // SAFETY: WIC validates the requested frame index on the open decoder.
    let frame = unsafe { decoder.GetFrame(0) }.map_err(io::Error::other)?;
    let (mut width, mut height) = (0, 0);
    // SAFETY: Both outputs are distinct, writable u32 values.
    unsafe { frame.GetSize(&mut width, &mut height) }.map_err(io::Error::other)?;
    let orientation = if format == ImageFormat::Jpeg {
        exif_orientation(&frame)
    } else {
        1
    };
    if (5..=8).contains(&orientation) {
        std::mem::swap(&mut width, &mut height);
    }
    let size = PixelSize::new(width, height).ok_or(io::ErrorKind::InvalidData)?;
    if u64::from(width) * u64::from(height) > RgbaImage::MAX_PIXELS as u64 {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let transform = match orientation {
        2 => WICBitmapTransformFlipHorizontal,
        3 => WICBitmapTransformRotate180,
        4 => WICBitmapTransformFlipVertical,
        // With WIC's 90° turn, a vertical flip reflects across the main diagonal
        // (EXIF 5) and a horizontal flip across the opposite diagonal (EXIF 7).
        5 => WICBitmapTransformOptions(
            WICBitmapTransformRotate90.0 | WICBitmapTransformFlipVertical.0,
        ),
        6 => WICBitmapTransformRotate90,
        7 => WICBitmapTransformOptions(
            WICBitmapTransformRotate90.0 | WICBitmapTransformFlipHorizontal.0,
        ),
        8 => WICBitmapTransformRotate270,
        _ => WICBitmapTransformRotate0,
    };
    if format == ImageFormat::Jpeg
        && orientation == 1
        && let Some(canvas) = canvas
        && !cancelled()
        && let Ok(Some(image)) = jpeg_preview(&factory, &frame, size, canvas)
    {
        preview(size, image);
    }
    if cancelled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let mut image = RgbaImage::allocate(size)?;
    // SAFETY: The format GUID and source interfaces stay valid on the decoding thread.
    let rgba = unsafe {
        if transform == WICBitmapTransformRotate0 {
            WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &frame)
        } else {
            let rotated = factory
                .CreateBitmapFlipRotator()
                .map_err(io::Error::other)?;
            rotated
                .Initialize(&frame, transform)
                .map_err(io::Error::other)?;
            WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &rotated)
        }
    }
    .map_err(io::Error::other)?;
    // Sequential strips let a superseding command interrupt a slow decode. WIC's
    // flip rotator can read backwards, so avoid restarting its codec per strip.
    let rows = if transform == WICBitmapTransformRotate0 {
        (1_048_576 / width).clamp(1, height)
    } else {
        height
    };
    let stride = width as usize * 4;
    for (i, bytes) in image
        .pixels_mut()
        .chunks_mut(stride * rows as usize)
        .enumerate()
    {
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let rect = WICRect {
            X: 0,
            Y: (i as u32 * rows) as i32,
            Width: width as i32,
            Height: (bytes.len() / stride) as i32,
        };
        // SAFETY: Each slice spans exactly the requested whole rows. The checked
        // allocation bounds all coordinates, byte counts and the RGBA stride.
        unsafe { rgba.CopyPixels(&rect, width * 4, bytes) }.map_err(io::Error::other)?;
    }
    Ok((image, format))
}

fn jpeg_preview(
    factory: &IWICImagingFactory,
    frame: &IWICBitmapFrameDecode,
    source: PixelSize,
    canvas: PixelSize,
) -> io::Result<Option<RgbaImage>> {
    let (w, h) = (source.width.get() as f64, source.height.get() as f64);
    let scale = (canvas.width.get() as f64 / w).min(canvas.height.get() as f64 / h);
    if scale > 0.5 || w * h < 4_000_000. {
        return Ok(None);
    }
    let width = (w * scale).round().max(1.) as u32;
    let height = (h * scale).round().max(1.) as u32;
    let mut image =
        RgbaImage::allocate(PixelSize::new(width, height).ok_or(io::ErrorKind::InvalidData)?)?;
    // SAFETY: The scaler consumes the original frame in this apartment, allowing
    // WIC to use native JPEG shrink-on-decode. The output covers the exact buffer.
    unsafe {
        let scaler = factory.CreateBitmapScaler().map_err(io::Error::other)?;
        scaler
            .Initialize(frame, width, height, WICBitmapInterpolationModeFant)
            .map_err(io::Error::other)?;
        let rgba = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &scaler)
            .map_err(io::Error::other)?;
        rgba.CopyPixels(std::ptr::null(), width * 4, image.pixels_mut())
            .map_err(io::Error::other)?;
    }
    image.refresh_opacity();
    Ok(Some(image))
}

fn exif_orientation(frame: &IWICBitmapFrameDecode) -> u16 {
    // SAFETY: The optional JPEG IFD tag is read into an empty variant in this apartment.
    // WIC owns the reader. We release the variant once after extracting its scalar value.
    unsafe {
        let Ok(reader) = frame.GetMetadataQueryReader() else {
            return 1;
        };
        let mut tag = PROPVARIANT::default();
        if reader
            .GetMetadataByName(w!("/app1/ifd/{ushort=274}"), &mut tag)
            .is_err()
        {
            return 1;
        }
        let value = PropVariantToUInt16WithDefault(&tag, 1);
        let _ = PropVariantClear(&mut tag);
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequential_png_strips_roundtrip_and_support_mid_decode_cancellation() {
        use std::cell::Cell;
        let path = std::env::temp_dir().join(format!("glint-rows-{}.png", std::process::id()));
        let mut source = RgbaImage::allocate(PixelSize::new(2048, 517).unwrap()).unwrap();
        for (i, row) in source.pixels_mut().chunks_mut(2048 * 4).enumerate() {
            row.as_chunks_mut::<4>().0.fill([i as u8, 80, 40, 255]);
        }
        save_png_copy(&path, &source).unwrap();
        let checks = Cell::new(0);
        let cancel = || {
            checks.set(checks.get() + 1);
            checks.get() >= 3
        };
        assert!(
            matches!(decode_progressive(&path, None, &cancel, &mut |_,_| panic!()), Err(e) if e.kind() == io::ErrorKind::Interrupted)
        );
        let decoded = decode_image(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(decoded.pixels(), source.pixels());
    }

    #[test]
    fn decodes_real_png_and_rejects_non_image() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let image = decode_image(&root.join("../glint-app/assets/window.png")).unwrap();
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
        assert!(decode_image(&root.join("Cargo.toml")).is_err());
        assert!(decode_image(Path::new("bad\0name")).is_err());
    }

    #[test]
    fn decodes_padded_bottom_up_bmp_into_top_down_rgba() {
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
        let _ = fs::remove_file(path);
        assert_eq!(image.size(), PixelSize::new(1, 2).unwrap());
        assert_eq!(image.pixels(), [0, 255, 0, 255, 255, 0, 0, 255]);
    }
}
