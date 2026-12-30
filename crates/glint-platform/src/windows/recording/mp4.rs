//! Synchronous Media Foundation writer. Accept only cropped, top-down BGRA rows.

use super::super::export::wide_path;
use glint_core::image::PixelSize;
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};
use windows::{
    Win32::{Media::MediaFoundation::*, Storage::FileSystem::MoveFileW},
    core::{GUID, PCWSTR},
};

pub(super) const FPS: u32 = 30;

struct PendingFile {
    path: PathBuf,
    discard: bool,
}

impl Drop for PendingFile {
    fn drop(&mut self) {
        if self.discard
            && let Err(error) = fs::remove_file(&self.path)
            && error.kind() != io::ErrorKind::NotFound
        {
            eprintln!(
                "Glint unfinished recording cleanup failed ({:?})",
                error.kind()
            );
        }
    }
}

pub(super) struct Writer {
    sink: IMFSinkWriter,
    stream: u32,
    size: PixelSize,
    pending: Option<(IMFSample, i64)>,
    // Drop the stream before trying to remove an unfinished file.
    temp: PendingFile,
    destination: Vec<u16>,
}

fn packed(high: u32, low: u32) -> u64 {
    (u64::from(high) << 32) | u64::from(low)
}

fn media_type(size: PixelSize, subtype: &GUID) -> io::Result<IMFMediaType> {
    // SAFETY: This worker owns Media Foundation and provides stable GUID pointers.
    unsafe {
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        kind.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        kind.SetUINT64(
            &MF_MT_FRAME_SIZE,
            packed(size.width.get(), size.height.get()),
        )?;
        kind.SetUINT64(&MF_MT_FRAME_RATE, packed(FPS, 1))?;
        kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, packed(1, 1))?;
        kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        Ok(kind)
    }
}

impl Writer {
    pub(super) fn open(path: &Path, size: PixelSize) -> io::Result<Self> {
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mp4"))
            || path
                .file_name()
                .is_none_or(|name| name.as_encoded_bytes().contains(&b':'))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if path.try_exists()? {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let destination = wide_path(path)?;
        let (width, height) = (size.width.get(), size.height.get());
        glint_media::video::dimensions(width, height)?;
        let target = media_type(size, &MFVideoFormat_H264)?;
        let input = media_type(size, &MFVideoFormat_RGB32)?;
        let scratch = path.with_file_name(format!("Glint-part-{:?}.mp4", GUID::new()?));
        let wide = wide_path(&scratch)?;
        let temp;
        // SAFETY: Use a terminated, exclusive local path. Never open an existing
        // destination for writing. The stream is held until the writer releases it.
        let file = unsafe {
            MFCreateFile(
                MF_ACCESSMODE_READWRITE,
                MF_OPENMODE_FAIL_IF_EXIST,
                MF_FILEFLAGS_NONE,
                PCWSTR(wide.as_ptr()),
            )
        }?;
        temp = PendingFile {
            path: scratch,
            discard: true,
        };
        // SAFETY: All COM references belong to this worker. Both stream types use
        // the same validated dimensions. The byte stream has exclusive write access.
        let (sink, stream) = unsafe {
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 1)?;
            let attributes = attributes.ok_or(io::ErrorKind::InvalidData)?;
            attributes.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
            let sink = MFCreateSinkWriterFromURL(PCWSTR::null(), &file, &attributes)?;
            target.SetUINT32(
                &MF_MT_AVG_BITRATE,
                (width * height * 5).clamp(750_000, 40_000_000),
            )?;
            let stream = sink.AddStream(&target)?;
            input.SetUINT32(&MF_MT_DEFAULT_STRIDE, width * 4)?;
            sink.SetInputMediaType(stream, &input, None)?;
            sink.BeginWriting()?;
            (sink, stream)
        };
        Ok(Self {
            sink,
            stream,
            size,
            pending: None,
            temp,
            destination,
        })
    }

    pub(super) fn push(&mut self, bytes: &[u8], pitch: usize, at: Duration) -> io::Result<()> {
        let stride = self.size.width.get() as usize * 4;
        let height = self.size.height.get() as usize;
        let required = pitch
            .checked_mul(height - 1)
            .and_then(|offset| offset.checked_add(stride));
        if pitch < stride || required.is_none_or(|len| bytes.len() < len) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let time = ticks(at)?;
        if self.pending.as_ref().is_some_and(|(_, last)| time <= *last) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.send_pending(time)?;
        let length = stride * height;
        // SAFETY: The bounded 4K frame fits u32. This new buffer is exclusively
        // locked on this worker and capacity is checked before the row copies.
        let buffer = unsafe { MFCreateMemoryBuffer(length as u32) }?;
        let mut data = std::ptr::null_mut();
        let mut capacity = 0;
        // SAFETY: Output slots stay live until Lock returns. No other user exists.
        unsafe { buffer.Lock(&mut data, Some(&mut capacity), None) }?;
        if data.is_null() || capacity < length as u32 {
            // SAFETY: Balance the preceding successful lock even for invalid output.
            unsafe { buffer.Unlock() }?;
            return Err(io::ErrorKind::InvalidData.into());
        }
        for row in 0..height {
            // SAFETY: Each input row was checked against pitch and total length.
            // The distinct output allocation covers length bytes, including this
            // row. Do not create a reference to the uninitialized destination.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    bytes.as_ptr().add(row * pitch),
                    data.add(row * stride),
                    stride,
                );
            }
        }
        // SAFETY: The buffer is fully initialized. Release the sole lock before
        // giving the sample its own reference. All calls remain on this worker.
        let sample = unsafe {
            buffer.Unlock()?;
            buffer.SetCurrentLength(length as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(time)?;
            sample
        };
        self.pending = Some((sample, time));
        Ok(())
    }

    fn send_pending(&mut self, next: i64) -> io::Result<()> {
        if let Some((sample, at)) = self.pending.take() {
            // SAFETY: The sink has begun writing. Both the sample and stream
            // index came from this worker. Durations use positive 100 ns units.
            unsafe {
                sample.SetSampleDuration((next - at).max(1))?;
                self.sink.WriteSample(self.stream, &sample)?;
            }
        }
        Ok(())
    }

    pub(super) fn finish(mut self, end: Duration) -> io::Result<Option<(PathBuf, io::Error)>> {
        if self.pending.is_none() {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.send_pending(ticks(end)?)?;
        // SAFETY: The synchronous writer has no outstanding client callbacks.
        unsafe { self.sink.Finalize() }?;
        drop(self.sink);
        let from = wide_path(&self.temp.path)?;
        // After successful finalization leave a recoverable sibling if publication
        // fails, including a destination created while recording.
        self.temp.discard = false;
        // SAFETY: Both file names remain terminated and live for the move.
        // MoveFileW refuses replacement, including a racing destination.
        let publication =
            unsafe { MoveFileW(PCWSTR(from.as_ptr()), PCWSTR(self.destination.as_ptr())) };
        Ok(publication.err().map(|error| {
            use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS};
            let kind = if [ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS]
                .iter()
                .any(|code| code.to_hresult() == error.code())
            {
                io::ErrorKind::AlreadyExists
            } else {
                io::ErrorKind::Other
            };
            (self.temp.path.clone(), io::Error::new(kind, error))
        }))
    }
}

fn ticks(at: Duration) -> io::Result<i64> {
    i64::try_from(at.as_nanos() / 100).map_err(|_| io::ErrorKind::InvalidInput.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::recording::Runtime;

    #[test]
    fn finalizes_moving_pixels_with_monotonic_timestamps_and_no_replacement() {
        let path = std::env::temp_dir().join(format!("glint-test-{:?}.mp4", GUID::new().unwrap()));
        let size = PixelSize::new(320, 180).unwrap();
        let _runtime = Runtime::start().unwrap();
        let mut movie = Writer::open(&path, size).unwrap();
        assert!(movie.push(&[], 1280, Duration::ZERO).is_err());
        let mut pixels = vec![0; 1280 * 180];
        for i in 0..30 {
            pixels[..1280 * 90].fill(255);
            pixels[1280 * 90..].fill(if i < 15 { 0 } else { 140 });
            movie
                .push(&pixels, 1280, Duration::from_nanos(i * 1_000_000_000 / 30))
                .unwrap();
        }
        assert!(movie.push(&pixels, 1280, Duration::ZERO).is_err());
        assert!(!path.exists());
        assert!(movie.finish(Duration::from_secs(1)).unwrap().is_none());
        let _cleanup = PendingFile {
            path: path.clone(),
            discard: true,
        };
        let bytes = fs::read(&path).unwrap();
        assert_eq!(&bytes[4..8], b"ftyp");
        assert!(
            matches!(Writer::open(&path, size), Err(e) if e.kind() == io::ErrorKind::AlreadyExists)
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
        #[cfg(feature = "sdl3")]
        {
            let mut presenter = crate::SdlPresenter::new(size).unwrap();
            let mut decoded = Vec::new();
            crate::decode_system_video(&path, &|| false, &mut |frame| {
                assert_eq!(frame.size(), size);
                presenter.present_video(&frame)?;
                presenter.with_rgba(|visible, pixels| {
                    assert_eq!(visible, size);
                    decoded.push((frame.position(), pixels[1280 * 30], pixels[1280 * 150]));
                })?;
                Ok(())
            })
            .unwrap();
            assert_eq!(decoded.len(), 30);
            assert!(decoded.windows(2).all(|p| p[0].0 < p[1].0));
            assert!(
                decoded[0].1 > 220 && decoded[0].2 < 30,
                "first frame {:?}",
                decoded[0]
            );
            assert!(decoded[29].1 > 220 && decoded[29].2.abs_diff(140) < 20);
        }
    }
}
