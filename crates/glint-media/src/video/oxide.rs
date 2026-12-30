//! Decode a local clip on the caller's worker. Only owned planes cross threads.

use super::{MAX_BYTES, MAX_PIXELS, Storage, Timeline, VideoFrame, dimensions, plane_len};
use oxideav_core::{CodecParameters, Error, Frame, MediaType, PixelFormat, RuntimeContext};
use std::{
    fs::File,
    io::{self, Seek},
    path::Path,
    time::Duration,
};

/// Decodes the first video stream, including delayed frames at EOF.
/// Checks cancellation between packets and before each delivery. The sink
/// may apply backpressure or cancel by returning an error.
///
/// # Errors
/// Returns `Unsupported` for missing codecs or layouts. Preserves I/O failures,
/// malformed data, resource limits, cancellation and sink errors separately.
pub fn decode(
    path: &Path,
    cancelled: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(VideoFrame) -> io::Result<()>,
) -> io::Result<()> {
    decode_from(path, Duration::ZERO, cancelled, emit)
}

/// Decodes a stream starting at the nearest keyframe before `start`.
///
/// # Errors
/// Returns the same errors as [`decode`]. A demuxer that cannot seek returns
/// `Unsupported` without delivering a partial frame sequence.
pub fn decode_from(
    path: &Path,
    start: Duration,
    cancelled: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(VideoFrame) -> io::Result<()>,
) -> io::Result<()> {
    check_cancelled(cancelled)?;
    let mut file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut ctx = RuntimeContext::new();
    oxideav_meta::register_all(&mut ctx);
    let hint = path
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase);
    let format = ctx
        .containers
        .probe_input(&mut file, hint.as_deref())
        .map_err(classify)?;
    file.rewind()?;
    let mut input = ctx
        .containers
        .open_demuxer(&format, Box::new(file), &ctx.codecs)
        .map_err(classify)?;
    let mut stream = input
        .streams()
        .iter()
        .find(|s| s.params.media_type == MediaType::Video)
        .cloned()
        .ok_or(io::ErrorKind::Unsupported)?;
    let params = &mut stream.params;
    if let (Some(w), Some(h)) = (params.width, params.height) {
        dimensions(w, h)?;
    }
    params.limits.max_pixels_per_frame = MAX_PIXELS;
    // A 10-bit source stores two bytes per sample until display preparation.
    params.limits.max_alloc_bytes_per_frame = (2 * MAX_BYTES) as u64;
    let mut decoder = ctx.codecs.first_decoder(params).map_err(classify)?;
    input.set_active_streams(&[stream.index]);
    let mut timeline = None;
    let mut seek_target = None;
    if !start.is_zero() {
        let target = stream.time_base.ticks_of(start.as_secs_f64());
        if target <= 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let actual = input.seek_to(stream.index, target).map_err(classify)?;
        decoder.reset().map_err(classify)?;
        let seconds = stream.time_base.seconds_of(actual);
        if !seconds.is_finite() || seconds < 0. {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let position =
            Duration::try_from_secs_f64(seconds).map_err(|_| io::ErrorKind::InvalidData)?;
        let fps = params.frame_rate.map_or(0., |rate| rate.as_f64());
        let mut clock = Timeline::new(stream.time_base.seconds_of(1), fps);
        clock.anchor(position, Some(actual));
        timeline = Some(clock);
        seek_target = Some(start);
    }
    loop {
        check_cancelled(cancelled)?;
        let draining = match input.next_packet() {
            Ok(packet) if packet.stream_index != stream.index => continue,
            Ok(packet) => {
                decoder.send_packet(&packet).map_err(classify)?;
                false
            }
            Err(Error::Eof) => {
                decoder.flush().map_err(classify)?;
                true
            }
            Err(e) => return Err(classify(e)),
        };
        loop {
            check_cancelled(cancelled)?;
            match decoder.receive_frame() {
                Ok(Frame::Video(frame)) => {
                    if let Some(output) = decoder.output_params() {
                        params.merge_output_params(&output);
                    }
                    let clock = timeline.get_or_insert_with(|| {
                        let fps = params.frame_rate.map_or(0., |rate| rate.as_f64());
                        Timeline::new(stream.time_base.seconds_of(1), fps)
                    });
                    let position = clock.advance(frame.pts);
                    if seek_target.is_some_and(|target| position < target) {
                        continue;
                    }
                    seek_target = None;
                    emit(prepare(frame, params, position)?)?;
                }
                Ok(Frame::StreamParams(output)) => {
                    params.merge_output_params(&output);
                }
                Ok(_) => return Err(io::ErrorKind::Unsupported.into()),
                Err(Error::NeedMore | Error::Eof) => break,
                Err(e) => return Err(classify(e)),
            }
        }
        if draining {
            return timeline
                .map(|_| ())
                .ok_or_else(|| io::ErrorKind::InvalidData.into());
        }
    }
}

fn check_cancelled(cancelled: &dyn Fn() -> bool) -> io::Result<()> {
    if cancelled() {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        Ok(())
    }
}

fn classify(error: Error) -> io::Error {
    let kind = match error {
        Error::Io(e) => return e,
        Error::Unsupported(_) | Error::CodecNotFound(_) | Error::FormatNotFound(_) => {
            io::ErrorKind::Unsupported
        }
        Error::ResourceExhausted(_) => io::ErrorKind::FileTooLarge,
        _ => io::ErrorKind::InvalidData,
    };
    io::Error::new(kind, error)
}

fn prepare(
    mut frame: oxideav_core::VideoFrame,
    params: &CodecParameters,
    position: Duration,
) -> io::Result<VideoFrame> {
    let size = dimensions(
        params.width.ok_or(io::ErrorKind::InvalidData)?,
        params.height.ok_or(io::ErrorKind::InvalidData)?,
    )?;
    let bytes_per_sample = match params.pixel_format {
        Some(PixelFormat::Yuv420P) => 1,
        Some(PixelFormat::Yuv420P10Le) => 2,
        _ => return Err(io::ErrorKind::Unsupported.into()),
    };
    if frame.image_planes().len() != 3 {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let mut budget = MAX_BYTES * bytes_per_sample;
    for (i, plane) in frame.planes[..3].iter_mut().enumerate() {
        let divisor = if i == 0 { 1 } else { 2 };
        let width = size.width.get() as usize / divisor;
        let rows = size.height.get() as usize / divisor;
        if !plane.stride.is_multiple_of(bytes_per_sample) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let len = plane_len(width, rows, plane.stride / bytes_per_sample)? * bytes_per_sample;
        if plane.data.len() < len {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // A codec may pad the bottom to a macroblock boundary. SDL requires
        // exactly pitch * visible rows. Keep the capacity in the byte budget.
        plane.data.truncate(len);
        budget = budget
            .checked_sub(plane.data.capacity())
            .ok_or(io::ErrorKind::FileTooLarge)?;
        if bytes_per_sample == 2 {
            // SDL's IYUV input is 8-bit. Reduce only visible SDR samples on
            // the worker, ignoring row padding. This is not HDR tone mapping.
            let mut display = Vec::new();
            display
                .try_reserve_exact(width * rows)
                .map_err(io::Error::other)?;
            for row in plane.data.chunks_exact(plane.stride) {
                for pair in row[..2 * width].as_chunks::<2>().0 {
                    let sample = u16::from_le_bytes([pair[0], pair[1]]);
                    if sample > 1023 {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                    display.push((sample >> 2) as u8);
                }
            }
            plane.data = display;
            plane.stride = width;
        }
    }
    let planes = std::array::from_fn(|i| {
        let p = &mut frame.planes[i];
        (std::mem::take(&mut p.data), p.stride)
    });
    Ok(VideoFrame {
        size,
        position,
        data: Storage::I420(planes),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxideav_core::VideoPlane;

    #[test]
    fn decodes_the_fixture_in_order_and_honors_cancellation() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../e2e/fixtures/colors.webm");
        let mut frames = Vec::new();
        decode(&path, &|| false, &mut |frame| {
            frames.push(frame.position().as_millis());
            Ok(())
        })
        .unwrap();
        assert_eq!(frames, (0..30).map(|i| i * 100).collect::<Vec<u128>>());
        let stop = std::cell::Cell::new(false);
        let error = decode(&path, &|| stop.get(), &mut |_| {
            assert!(!stop.replace(true));
            Ok(())
        })
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    }

    #[test]
    fn seeks_the_fixture_to_a_keyframe_before_the_requested_position() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../e2e/fixtures/colors.webm");
        let mut positions = Vec::new();
        decode_from(&path, Duration::from_secs(1), &|| false, &mut |frame| {
            positions.push(frame.position());
            if positions.len() == 3 {
                return Err(io::ErrorKind::Interrupted.into());
            }
            Ok(())
        })
        .unwrap_err();
        assert!(
            positions
                .first()
                .is_some_and(|position| *position >= Duration::from_secs(1))
        );
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn checks_each_plane_and_never_guesses_high_bit_depth() {
        let mut params = CodecParameters::video("h264".into());
        params.width = Some(4);
        params.height = Some(2);
        params.pixel_format = Some(PixelFormat::Yuv420P);
        let mut frame = oxideav_core::VideoFrame {
            pts: None,
            planes: vec![
                VideoPlane {
                    stride: 6,
                    data: vec![16; 18],
                },
                VideoPlane {
                    stride: 2,
                    data: vec![128; 2],
                },
                VideoPlane {
                    stride: 2,
                    data: vec![128; 2],
                },
            ],
        };
        let valid = prepare(frame.clone(), &params, Duration::ZERO).unwrap();
        let super::super::Planes::I420([(y, _), ..]) = valid.planes() else {
            panic!()
        };
        assert_eq!(y.len(), 12);
        for pitch in [1, usize::MAX] {
            frame.planes[1].stride = pitch;
            assert!(prepare(frame.clone(), &params, Duration::ZERO).is_err());
        }
        frame.planes[1].stride = 2;
        params.pixel_format = Some(PixelFormat::Yuv420P10Le);
        assert!(prepare(frame.clone(), &params, Duration::ZERO).is_err());
        params.pixel_format = Some(PixelFormat::Yuv420P);
        frame.planes[2].data.pop();
        assert!(prepare(frame, &params, Duration::ZERO).is_err());
    }

    #[test]
    fn reduces_declared_10_bit_samples_and_skips_row_padding() {
        let mut params = CodecParameters::video("vp9".into());
        params.width = Some(2);
        params.height = Some(2);
        params.pixel_format = Some(PixelFormat::Yuv420P10Le);
        let mut frame = oxideav_core::VideoFrame {
            pts: None,
            planes: vec![
                VideoPlane {
                    stride: 6,
                    data: vec![0, 0, 0, 1, 255, 255, 0, 2, 255, 3, 255, 255],
                },
                VideoPlane {
                    stride: 2,
                    data: vec![0, 2],
                },
                VideoPlane {
                    stride: 2,
                    data: vec![0, 2],
                },
            ],
        };
        let valid = prepare(frame.clone(), &params, Duration::ZERO).unwrap();
        let super::super::Planes::I420([(y, pitch), ..]) = valid.planes() else {
            panic!()
        };
        assert_eq!((y, pitch), (&[0, 64, 128, 255][..], 2));
        frame.planes[1].data[1] = 4;
        assert!(prepare(frame, &params, Duration::ZERO).is_err());
    }
}
