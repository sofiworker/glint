//! Synchronous Media Foundation fallback. All COM objects stay on the decode worker.

use glint_core::image::{CropRect, PixelSize};
use glint_media::video::{Timeline, VideoFrame, dimensions};
use std::{io, os::windows::ffi::OsStrExt, path::Path, time::Duration};
use windows::{
    Win32::{
        Media::MediaFoundation::*,
        System::Com::{
            COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize, StructuredStorage::PROPVARIANT,
        },
    },
    core::PCWSTR,
};

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: The guard is local to the worker that successfully initialized COM.
        unsafe { CoUninitialize() }
    }
}

struct Foundation;

impl Drop for Foundation {
    fn drop(&mut self) {
        // SAFETY: All reader and buffer references have already been released.
        if unsafe { MFShutdown() }.is_err() {
            eprintln!("Glint Media Foundation shutdown failed");
        }
    }
}

/// Tries the installed Windows codecs for one local file. Call on a worker
/// outside an STA. Each delivered frame owns a copy of the NV12 sample.
///
/// # Errors
/// Reports invalid paths, COM and codec failures, unsupported format changes,
/// invalid buffers, cancellation and errors returned by the sink.
pub fn decode_system_video(
    path: &Path,
    cancelled: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(VideoFrame) -> io::Result<()>,
) -> io::Result<()> {
    decode_system_video_from(path, Duration::ZERO, cancelled, emit)
}

/// Tries the installed Windows codecs and seeks before the first sample.
///
/// # Errors
/// Reports the same errors as [`decode_system_video`].
pub fn decode_system_video_from(
    path: &Path,
    start: Duration,
    cancelled: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(VideoFrame) -> io::Result<()>,
) -> io::Result<()> {
    if cancelled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let mut name: Vec<_> = path.as_os_str().encode_wide().collect();
    if name.contains(&0) || !path.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    name.push(0);
    // SAFETY: Initialize only this worker. Both S_OK and S_FALSE require a matching release.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
    let _apartment = Apartment;
    // SAFETY: The worker has a live COM apartment and is not an MF callback thread.
    unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }?;
    let _foundation = Foundation;
    // SAFETY: The name is a terminated UTF-16 path live through MFCreateFile.
    // Open a read-only file stream, with no URL resolver or asynchronous callbacks.
    let reader = unsafe {
        let stream = MFCreateFile(
            MF_ACCESSMODE_READ,
            MF_OPENMODE_FAIL_IF_NOT_EXIST,
            MF_FILEFLAGS_NONE,
            PCWSTR(name.as_ptr()),
        )?;
        let reader = MFCreateSourceReaderFromByteStream(&stream, None)?;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(VIDEO, true)?;
        reader
    };
    configure(&reader)?;
    let (mut layout, mut timeline) = output_layout(&reader)?;
    let mut seek_pending = !start.is_zero();
    let mut seek_target = seek_pending.then_some(start);
    if seek_pending {
        let ticks = start.as_secs_f64() * 10_000_000.;
        if !ticks.is_finite() || ticks > i64::MAX as f64 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let ticks = ticks.round() as i64;
        let position = PROPVARIANT::from(ticks);
        // SAFETY: The reader and PROPVARIANT are live on this worker for the
        // synchronous call. The media-time GUID and 100 ns value are valid for
        // IMFSourceReader::SetCurrentPosition.
        unsafe { reader.SetCurrentPosition(&TIME_FORMAT_MEDIA_TIME, &position) }?;
    }
    let mut delivered = false;
    while !cancelled() {
        let (mut flags, mut pts, mut sample) = (0, 0, None);
        // SAFETY: All output slots are local to this synchronous read. The reader
        // remains on its creating thread, and no source callbacks are registered.
        unsafe {
            reader.ReadSample(
                VIDEO,
                0,
                None,
                Some(&mut flags),
                Some(&mut pts),
                Some(&mut sample),
            )
        }?;
        if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
            return Err(io::Error::other("video source reader failed"));
        }
        if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
            // Some transforms renegotiate on the first sample. Revalidate the
            // actual format before reading any bytes and retain the session clock.
            (layout, _) = output_layout(&reader)?;
        }
        if let Some(sample) = sample {
            if seek_pending {
                if pts < 0 {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let position = Duration::try_from_secs_f64(pts as f64 / 10_000_000.)
                    .map_err(|_| io::ErrorKind::InvalidData)?;
                timeline.anchor(position, Some(pts));
                seek_pending = false;
            }
            let position = timeline.advance(Some(pts));
            if seek_target.is_some_and(|target| position < target) {
                continue;
            }
            seek_target = None;
            let frame = copy_sample(&sample, &layout, position)?;
            drop(sample);
            emit(frame)?;
            delivered = true;
        }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            return if delivered {
                Ok(())
            } else {
                Err(io::ErrorKind::InvalidData.into())
            };
        }
    }
    Err(io::ErrorKind::Interrupted.into())
}

fn configure(reader: &IMFSourceReader) -> io::Result<()> {
    // SAFETY: Immutable GUIDs and live COM objects are used synchronously on
    // the reader's worker. No unvalidated geometry is used for allocation.
    unsafe {
        let native = reader.GetNativeMediaType(VIDEO, 0)?;
        let packed = native.GetUINT64(&MF_MT_FRAME_SIZE)?;
        dimensions((packed >> 32) as u32, packed as u32)?;
        let output = MFCreateMediaType()?;
        output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        output.SetUINT64(&MF_MT_FRAME_SIZE, packed)?;
        reader.SetCurrentMediaType(VIDEO, None, &output)?;
    }
    Ok(())
}

struct Layout {
    coded: PixelSize,
    visible: CropRect,
    pitch: usize,
}

fn visible_area(media: &IMFMediaType, coded: PixelSize) -> io::Result<CropRect> {
    // The H.264 transform can renegotiate a padded texture on its first sample.
    // Only accept a complete, integer and chroma-aligned display aperture.
    for key in [MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_GEOMETRIC_APERTURE] {
        let mut bytes = [0; size_of::<MFVideoArea>()];
        let mut length = 0;
        // SAFETY: GetBlob receives a bounded output slice and a live length slot.
        match unsafe { media.GetBlob(&key, &mut bytes, Some(&mut length)) } {
            Err(error) if error.code() == MF_E_ATTRIBUTENOTFOUND => continue,
            Err(error) => return Err(error.into()),
            Ok(()) if length as usize != bytes.len() => {
                return Err(io::ErrorKind::InvalidData.into());
            }
            Ok(()) => {}
        }
        // SAFETY: The entire C structure was read. All fields are integer values.
        let area = unsafe { bytes.as_ptr().cast::<MFVideoArea>().read_unaligned() };
        if area.OffsetX.fract != 0 || area.OffsetY.fract != 0 {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let visible = CropRect {
            x: area.OffsetX.value as u32,
            y: area.OffsetY.value as u32,
            size: dimensions(area.Area.cx as u32, area.Area.cy as u32)?,
        };
        if !visible.fits_within(coded) || (visible.x | visible.y) & 1 != 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        return Ok(visible);
    }
    Ok(CropRect {
        x: 0,
        y: 0,
        size: coded,
    })
}

fn output_layout(reader: &IMFSourceReader) -> io::Result<(Layout, Timeline)> {
    // SAFETY: All attributes are queried synchronously on the reader's worker
    // with stable GUID pointers. The returned scalar values are checked below.
    let (actual, current, stride, rate) = unsafe {
        let actual = reader.GetCurrentMediaType(VIDEO)?;
        if actual.GetGUID(&MF_MT_SUBTYPE)? != MFVideoFormat_NV12 {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let size = actual.GetUINT64(&MF_MT_FRAME_SIZE)?;
        // Absent an explicit stride, contiguous NV12 uses the visible width
        // (the upper half of MF_MT_FRAME_SIZE) for both planes.
        let stride = actual
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .unwrap_or((size >> 32) as u32);
        let rate = actual.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0);
        (actual, size, stride as i32, rate)
    };
    let size = dimensions((current >> 32) as u32, current as u32)?;
    if stride < size.width.get() as i32 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let fps = (rate >> 32) as f64 / (rate as u32) as f64;
    let visible = visible_area(&actual, size)?;
    Ok((
        Layout {
            coded: size,
            visible,
            pitch: stride as usize,
        },
        Timeline::new(1e-7, fps),
    ))
}

fn copy_sample(sample: &IMFSample, layout: &Layout, position: Duration) -> io::Result<VideoFrame> {
    let (mut data, mut capacity, mut length) = (std::ptr::null_mut(), 0, 0);
    // SAFETY: The worker owns the sample. The three output slots live through
    // Lock and the returned contiguous buffer stays alive until Unlock.
    let buffer = unsafe {
        let buffer = sample.ConvertToContiguousBuffer()?;
        buffer.Lock(&mut data, Some(&mut capacity), Some(&mut length))?;
        buffer
    };
    let frame = if data.is_null() || length > capacity || length as usize > isize::MAX as usize {
        Err(io::ErrorKind::InvalidData.into())
    } else {
        // SAFETY: The locked contiguous buffer grants read access to its current
        // length. No other sample users exist. nv12 copies before the unlock below.
        let bytes = unsafe { std::slice::from_raw_parts(data, length as usize) };
        VideoFrame::nv12_region(layout.coded, layout.visible, position, bytes, layout.pitch)
    };
    // SAFETY: No borrowed bytes escape the copy. This balances the successful
    // lock even when validating or copying the planes failed.
    unsafe { buffer.Unlock() }?;
    frame
}
