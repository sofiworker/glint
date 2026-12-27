//! Stream a fresh PNG into a sibling file before publishing it without replacement.

use super::{apartment, wide_path};
use glint_core::image::RgbaImage;
use std::{fs, io, path::Path};
use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS},
        Graphics::Imaging::*,
        Storage::FileSystem::MoveFileW,
        System::Com::{
            CLSCTX_INPROC_SERVER, CoCreateGuid, CoCreateInstance, IStream, STGC_DEFAULT,
            STGM_FAILIFTHERE, STGM_SHARE_EXCLUSIVE, STGM_WRITE,
        },
        UI::Shell::SHCreateStreamOnFileEx,
    },
    core::PCWSTR,
};

/// Saves the full straight-alpha image as a new PNG on a COM-compatible worker.
/// The destination must have a PNG extension. Source metadata is never copied.
///
/// # Errors
/// Returns `AlreadyExists` for a destination conflict. Other errors include invalid
/// paths, COM initialization failures, codec failures and filesystem errors.
pub fn save_png_copy(path: &Path, image: &RgbaImage) -> io::Result<()> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        || path
            .file_name()
            .is_none_or(|name| name.as_encoded_bytes().contains(&b':'))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let destination = wide_path(path)?;
    let _apartment = apartment()?;
    // SAFETY: CoCreateGuid returns an owned value with no caller-provided pointers.
    let id = unsafe { CoCreateGuid() }.map_err(io::Error::other)?;
    let temp = path.with_file_name(format!(".glint-{id:?}.tmp"));
    let name = wide_path(&temp)?;
    // SAFETY: The name is NUL-terminated. FAILIFTHERE with fCreate=true creates
    // a new file exclusively, so cleanup only runs after successful creation.
    let stream = unsafe {
        SHCreateStreamOnFileEx(
            PCWSTR(name.as_ptr()),
            (STGM_WRITE | STGM_SHARE_EXCLUSIVE | STGM_FAILIFTHERE).0,
            0,
            true,
            None,
        )
    }
    .map_err(io::Error::other)?;
    let result = encode(stream, image).and_then(|()| {
        // SAFETY: Both paths remain valid through the call. MoveFileW never
        // replaces a destination that appeared while the encoder was running.
        unsafe { MoveFileW(PCWSTR(name.as_ptr()), PCWSTR(destination.as_ptr())) }.map_err(|error| {
            if [
                ERROR_ALREADY_EXISTS.to_hresult(),
                ERROR_FILE_EXISTS.to_hresult(),
            ]
            .contains(&error.code())
            {
                io::Error::new(io::ErrorKind::AlreadyExists, error)
            } else {
                io::Error::other(error)
            }
        })
    });
    if result.is_err()
        && let Err(error) = fs::remove_file(&temp)
    {
        eprintln!(
            "Glint PNG temporary file cleanup failed ({:?})",
            error.kind()
        );
    }
    result
}

fn encode(stream: IStream, image: &RgbaImage) -> io::Result<()> {
    let width = image.size().width.get();
    let height = image.size().height.get();
    let stride = width * 4;
    // SAFETY: COM is initialized for this call. All interfaces stay on this
    // thread and drop before the caller publishes the file or leaves COM.
    let (encoder, frame) = unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(io::Error::other)?;
        let encoder = factory
            .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
            .map_err(io::Error::other)?;
        encoder
            .Initialize(&stream, WICBitmapEncoderNoCache)
            .map_err(io::Error::other)?;
        let mut frame = None;
        encoder
            .CreateNewFrame(&mut frame, std::ptr::null_mut())
            .map_err(io::Error::other)?;
        let frame = frame.ok_or(io::ErrorKind::InvalidData)?;
        frame.Initialize(None).map_err(io::Error::other)?;
        frame.SetSize(width, height).map_err(io::Error::other)?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame
            .SetPixelFormat(&mut format)
            .map_err(io::Error::other)?;
        if format != GUID_WICPixelFormat32bppBGRA {
            return Err(io::ErrorKind::Unsupported.into());
        }
        (encoder, frame)
    };
    // Convert straight RGBA to the PNG encoder's BGRA in whole-row strips.
    const TARGET_BYTES: usize = 256 * 1024;
    let rows = (TARGET_BYTES / stride as usize).max(1).min(height as usize);
    let mut strip = Vec::new();
    strip
        .try_reserve_exact(rows * stride as usize)
        .map_err(io::Error::other)?;
    for pixels in image.pixels().chunks(rows * stride as usize) {
        strip.clear();
        strip.extend_from_slice(pixels);
        for pixel in strip.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        // SAFETY: RgbaImage limits the complete frame to 256 MiB, so the stride
        // and byte count fit u32. Every strip contains an integral number of rows.
        unsafe { frame.WritePixels(strip.len() as u32 / stride, stride, &strip) }
            .map_err(io::Error::other)?;
    }
    // SAFETY: Every scanline has been written and all three objects remain live.
    unsafe {
        frame.Commit().map_err(io::Error::other)?;
        encoder.Commit().map_err(io::Error::other)?;
        stream.Commit(STGC_DEFAULT).map_err(io::Error::other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode_image;
    use glint_core::image::{PixelSize, QuarterTurn};

    #[test]
    fn rotated_png_roundtrips_across_strips_and_never_replaces_existing_files() {
        let mut original = RgbaImage::allocate(PixelSize::new(257, 320).unwrap()).unwrap();
        for (i, pixel) in original
            .pixels_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            *pixel = [i as u8, 10, 214, (i % 256) as u8];
        }
        let image = original.rotated(QuarterTurn::Right).unwrap();
        let dir = std::env::temp_dir().join(format!("glint-export-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("转向后 1.PNG");
        save_png_copy(&path, &image).unwrap();
        let decoded = decode_image(&path).unwrap();
        assert_eq!(decoded.size(), image.size());
        assert_eq!(decoded.pixels(), image.pixels());
        let bytes = fs::read(&path).unwrap();
        assert_eq!(
            save_png_copy(&path, &original).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
        for invalid in ["file.jpg", "file.png:hidden.png", "bad\0name.png"] {
            assert_eq!(
                save_png_copy(&dir.join(invalid), &image)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::InvalidInput
            );
        }
        assert!(save_png_copy(&dir.join("missing/out.png"), &image).is_err());
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
