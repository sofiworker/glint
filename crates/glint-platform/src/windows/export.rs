//! Stream a fresh PNG into a sibling file before publishing it without replacement.

use glint_media::{PixelFrame, encode_png};
use std::{
    fs,
    io::{self, BufWriter, Write},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};
use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS},
        Storage::FileSystem::MoveFileW,
    },
    core::PCWSTR,
};

pub(super) fn wide_path(path: &Path) -> io::Result<Vec<u16>> {
    let mut name: Vec<u16> = path.as_os_str().encode_wide().collect();
    if name.is_empty() || name.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    name.push(0);
    Ok(name)
}

/// Writes a new PNG at the working bit depth. Existing destinations are protected.
///
/// # Errors
/// Returns `AlreadyExists` for a destination conflict. Other errors include invalid
/// paths, codec failures and filesystem errors.
pub fn save_png_copy(path: &Path, image: &PixelFrame) -> io::Result<()> {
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
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let (temp, file) = loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_file_name(format!(".glint-{}-{id}.tmp", std::process::id()));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(&temp)
        {
            Ok(file) => break (temp, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let result = write_png(file, image).and_then(|()| {
        let name = wide_path(&temp)?;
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

fn write_png(file: fs::File, image: &PixelFrame) -> io::Result<()> {
    let mut writer = BufWriter::new(file);
    encode_png(&mut writer, image)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glint_core::image::{PixelSize, QuarterTurn};
    use glint_media::decode_with_format;

    #[test]
    fn rotated_png_roundtrips_across_strips_and_never_replaces_existing_files() {
        let mut original = PixelFrame::allocate(PixelSize::new(257, 320).unwrap()).unwrap();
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
        let decoded = decode_with_format(&path).unwrap().0;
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
