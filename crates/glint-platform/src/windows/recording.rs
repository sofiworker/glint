//! One worker owns capture, timestamps and file finalization.

mod mp4;
mod source;

use glint_core::image::{DesktopRect, PixelSize};

use crate::{RecordingCommand, RecordingOutcome, RecordingState};
use glint_media::video::recording_size;
use std::{
    io,
    num::NonZeroIsize,
    path::Path,
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};
use windows::Win32::{
    Media::MediaFoundation::{MF_VERSION, MFSTARTUP_FULL, MFShutdown, MFStartup},
    System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

struct Runtime;

impl Runtime {
    fn start() -> io::Result<Self> {
        // SAFETY: This worker has no STA, and both services are balanced on the
        // same thread after all capture and sink objects have been released.
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
            if let Err(error) = MFStartup(MF_VERSION, MFSTARTUP_FULL) {
                RoUninitialize();
                return Err(error.into());
            }
        }
        Ok(Self)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        // SAFETY: The nested recording scope has released its native objects.
        unsafe {
            if MFShutdown().is_err() {
                eprintln!("Glint recording shutdown failed");
            }
            RoUninitialize();
        }
    }
}

/// Excludes Glint's own top-level recording controls from Windows capture.
/// Call on the UI thread while the native window borrow is live. Windows clears
/// the setting on destruction. This is a presentation hint, not a security boundary.
///
/// # Errors
/// Reports a foreign window or a failure to apply display affinity.
pub fn exclude_recording_controls(window: NonZeroIsize) -> io::Result<()> {
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            GetWindowThreadProcessId, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE,
        },
    };
    let handle = HWND(window.get() as *mut _);
    let mut pid = 0;
    // SAFETY: Windows validates the opaque HWND. The live process ID slot is
    // written synchronously. SetWindowDisplayAffinity requires a local window.
    unsafe {
        if GetWindowThreadProcessId(handle, Some(&mut pid)) == 0 || pid != std::process::id() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        SetWindowDisplayAffinity(handle, WDA_EXCLUDEFROMCAPTURE)?;
    }
    Ok(())
}

/// Records a fixed rectangle within one physical monitor to a new, silent H.264
/// MP4. Call on a dedicated worker, never the UI or a Media Foundation callback.
/// Supply the source snapshot from selection. It is rechecked on start and resume.
/// The sender should wait for acknowledgement before toggling pause again.
/// Stop and sender disconnection both drain the encoder before returning.
/// A capture interruption after the first frame can yield a shorter playable file.
///
/// # Errors
/// Reports invalid geometry, a conflicting destination, unsupported capture or
/// encoder, missing first frame, or a failure to encode or finalize the file.
/// Check the outcome for an interrupted capture or a recovery file.
pub fn record_region(
    sources: &[crate::DisplaySource],
    bounds: DesktopRect,
    area: DesktopRect,
    path: &Path,
    commands: &Receiver<RecordingCommand>,
    notify: impl FnMut(RecordingState),
) -> io::Result<RecordingOutcome> {
    let size = recording_size(bounds, area)?;
    let _runtime = Runtime::start()?;
    // Flush pending window removals before requesting the first desktop frame.
    // SAFETY: DwmFlush takes no pointers and the worker holds no UI locks.
    unsafe { windows::Win32::Graphics::Dwm::DwmFlush() }?;
    record(path, size, commands, notify, || {
        if sources != crate::active_display_sources()? {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let mut source = source::Source::open(bounds, area)?;
        Ok(move |pixels: &mut [u8]| source.read(pixels))
    })
}

const PERIOD: Duration = Duration::from_nanos(1_000_000_000 / mp4::FPS as u64);
const FIRST_FRAME_TIMEOUT: Duration = Duration::from_secs(5);

// The Windows RGB converter negotiates a constant rate. Sub-frame segments at
// pause and stop can otherwise be discarded. Round the active clock to the
// nearest slot, retaining gaps on overload and one slot for each accepted frame.
#[derive(Default)]
struct MediaClock {
    next: u64,
}

impl MediaClock {
    fn stamp(&mut self, elapsed: Duration) -> Duration {
        let rate = u64::from(mp4::FPS);
        let fraction = (u64::from(elapsed.subsec_nanos()) * rate + 500_000_000) / 1_000_000_000;
        let slot = elapsed
            .as_secs()
            .saturating_mul(rate)
            .saturating_add(fraction)
            .max(self.next);
        self.next = slot.saturating_add(1);
        Duration::new(slot / rate, ((slot % rate) * 1_000_000_000 / rate) as u32)
    }
}

fn record<F: FnMut(&mut [u8]) -> io::Result<bool>>(
    path: &Path,
    size: PixelSize,
    commands: &Receiver<RecordingCommand>,
    mut notify: impl FnMut(RecordingState),
    mut open: impl FnMut() -> io::Result<F>,
) -> io::Result<RecordingOutcome> {
    let mut writer = mp4::Writer::open(path, size)?;
    let stride = size.width.get() as usize * 4;
    let length = stride * size.height.get() as usize;
    let mut pixels = Vec::new();
    pixels.try_reserve_exact(length).map_err(io::Error::other)?;
    pixels.resize(length, 0);
    let mut elapsed = Duration::ZERO;
    let mut clock = MediaClock::default();
    let mut interruption = None;
    let mut delivered = false;
    'session: loop {
        let mut read = match open() {
            Ok(source) => source,
            Err(error) => {
                interruption = Some(error);
                break;
            }
        };
        let opened = Instant::now();
        let mut started: Option<Instant> = None;
        let mut due = opened;
        loop {
            match commands.recv_timeout(due.saturating_duration_since(Instant::now())) {
                Err(RecvTimeoutError::Disconnected) | Ok(RecordingCommand::Stop) => {
                    if let Some(start) = started {
                        elapsed += start.elapsed();
                    }
                    break 'session;
                }
                Ok(RecordingCommand::Pause) if started.is_some() => break,
                Ok(_) => continue,
                Err(RecvTimeoutError::Timeout) => {}
            }
            let now = Instant::now();
            match read(&mut pixels) {
                Ok(false) if started.is_none() && opened.elapsed() < FIRST_FRAME_TIMEOUT => {
                    due = now + PERIOD;
                    continue;
                }
                Ok(false) if started.is_none() => {
                    interruption = Some(io::ErrorKind::TimedOut.into());
                    break 'session;
                }
                // The desktop may be static. Encode the last cropped frame, never
                // an uninitialized buffer or a frame from before a pause.
                Ok(_) => {}
                Err(error) => {
                    if let Some(start) = started {
                        elapsed += start.elapsed();
                    }
                    interruption = Some(error);
                    break 'session;
                }
            }
            let first = started.is_none();
            let start = *started.get_or_insert(now);
            let at = elapsed + now.duration_since(start);
            writer.push(&pixels, stride, clock.stamp(at))?;
            delivered = true;
            if first {
                notify(RecordingState::Recording(elapsed));
            }
            // Do not queue missed frames or try to catch up with a burst.
            due += PERIOD;
            if due <= Instant::now() {
                due = Instant::now() + PERIOD;
            }
        }
        if let Some(start) = started {
            elapsed += start.elapsed();
        }
        // No capture session, frame polling or encoder traffic during a pause.
        drop(read);
        notify(RecordingState::Paused(elapsed));
        loop {
            match commands.recv() {
                Ok(RecordingCommand::Resume) => break,
                Ok(RecordingCommand::Pause) => continue,
                _ => break 'session,
            }
        }
    }
    if !delivered {
        return Err(interruption.unwrap_or_else(|| io::ErrorKind::Interrupted.into()));
    }
    let recovery = writer.finish(clock.stamp(elapsed))?;
    let (path, publication_error) = match recovery {
        Some((path, error)) => (path, Some(error)),
        None => (path.to_owned(), None),
    };
    Ok(RecordingOutcome {
        path,
        interruption,
        publication_error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, fs, sync::mpsc};
    use windows::core::GUID;

    #[test]
    fn timestamps_hold_short_segments_without_accumulating_rounding_error() {
        let mut clock = MediaClock::default();
        assert_eq!(clock.stamp(Duration::ZERO), Duration::ZERO);
        assert_eq!(clock.stamp(Duration::from_millis(1)), PERIOD);
        assert_eq!(
            clock.stamp(Duration::from_millis(67)),
            Duration::from_nanos(66_666_666)
        );
        assert_eq!(clock.stamp(Duration::from_secs(2)), Duration::from_secs(2));
        for i in 1..=mp4::FPS {
            let at = clock.stamp(Duration::from_secs(2) + PERIOD * i);
            if i == mp4::FPS {
                assert_eq!(at, Duration::from_secs(3));
            }
        }
    }

    struct Temp(std::path::PathBuf);

    impl Temp {
        fn new() -> Self {
            Self(
                std::env::temp_dir()
                    .join(format!("Glint-synthetic-{:?}.mp4", GUID::new().unwrap())),
            )
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            if self.0.exists() {
                fs::remove_file(&self.0).unwrap();
            }
        }
    }

    #[test]
    fn pause_reopens_source_and_stop_drains_even_after_destination_race() {
        let _runtime = Runtime::start().unwrap();
        let path = Temp::new();
        let size = PixelSize::new(320, 180).unwrap();
        let (tx, rx) = mpsc::sync_channel(1);
        let opens = Cell::new(0);
        let mut states = vec![];
        let outcome = record(
            &path.0,
            size,
            &rx,
            |state| {
                states.push(state);
                match state {
                    RecordingState::Recording(_) if opens.get() == 1 => {
                        tx.send(RecordingCommand::Pause).unwrap()
                    }
                    RecordingState::Paused(_) => tx.send(RecordingCommand::Resume).unwrap(),
                    _ => {
                        fs::write(&path.0, b"untouched").unwrap();
                        tx.send(RecordingCommand::Stop).unwrap();
                    }
                }
            },
            || {
                opens.set(opens.get() + 1);
                let value = opens.get() * 80;
                Ok(move |pixels: &mut [u8]| {
                    pixels.fill(value);
                    Ok(true)
                })
            },
        )
        .unwrap();
        let recovery = Temp(outcome.path);
        assert_eq!(opens.get(), 2);
        assert!(
            matches!(states.as_slice(), [RecordingState::Recording(Duration::ZERO),
            RecordingState::Paused(a), RecordingState::Recording(b)] if a == b)
        );
        assert_eq!(
            outcome.publication_error.unwrap().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert!(outcome.interruption.is_none());
        assert_eq!(fs::read(&path.0).unwrap(), b"untouched");
        assert_eq!(&fs::read(&recovery.0).unwrap()[4..8], b"ftyp");
        #[cfg(feature = "sdl3")]
        {
            let mut shades = vec![];
            crate::decode_system_video(&recovery.0, &|| false, &mut |frame| {
                shades.push(frame.to_rgba8()?.pixels()[0]);
                Ok(())
            })
            .unwrap();
            assert!(shades.first().is_some_and(|v| v.abs_diff(80) < 12));
            assert!(shades.last().is_some_and(|v| v.abs_diff(160) < 12));
        }
    }

    #[test]
    #[ignore = "writes a new three-second synthetic demo to GLINT_SYNTHETIC_MP4"]
    fn synthetic_recording_demo() {
        let _runtime = Runtime::start().unwrap();
        let path = std::env::var_os("GLINT_SYNTHETIC_MP4").unwrap();
        let path = Path::new(&path);
        let size = PixelSize::new(640, 360).unwrap();
        let (tx, rx) = mpsc::sync_channel(1);
        let frames = Cell::new(0_usize);
        let mut pauses = 0;
        let start = Instant::now();
        let result = record(
            path,
            size,
            &rx,
            |state| {
                if let RecordingState::Paused(_) = state {
                    pauses += 1;
                    std::thread::sleep(Duration::from_millis(300));
                    tx.send(RecordingCommand::Resume).unwrap();
                }
            },
            || {
                Ok(|pixels: &mut [u8]| {
                    let offset = frames.get() * 6;
                    for (y, row) in pixels.as_chunks_mut::<2560>().0.iter_mut().enumerate() {
                        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                            *pixel = if (x.abs_diff(52 + offset)).pow(2) + (y.abs_diff(168)).pow(2)
                                < 36 * 36
                            {
                                [53, 179, 255, 255]
                            } else if y > 315 && y < 323 && x > 48 && x < 52 + offset {
                                [200, 222, 74, 255]
                            } else if x % 40 == 0 || y % 40 == 0 {
                                [82, 59, 43, 255]
                            } else {
                                [53, 34, 23, 255]
                            };
                        }
                    }
                    frames.set(frames.get() + 1);
                    match frames.get() {
                        45 => tx.send(RecordingCommand::Pause).unwrap(),
                        90 => tx.send(RecordingCommand::Stop).unwrap(),
                        _ => {}
                    }
                    Ok(true)
                })
            },
        )
        .unwrap();
        assert_eq!(frames.get(), 90);
        assert_eq!(pauses, 1);
        assert!(result.interruption.is_none() && result.publication_error.is_none());
        println!(
            "Synthetic 640x360 frames={} pauses={pauses} elapsed={:?}",
            frames.get(),
            start.elapsed()
        );
    }

    #[test]
    fn first_frame_failure_creates_no_output_and_interruption_preserves_a_clip() {
        let _runtime = Runtime::start().unwrap();
        let path = Temp::new();
        let (_tx, rx) = mpsc::channel();
        let size = PixelSize::new(320, 180).unwrap();
        for mut first in [false, true] {
            let has_frame = first;
            let result = record(
                &path.0,
                size,
                &rx,
                |_| {},
                || {
                    Ok(move |pixels: &mut [u8]| {
                        if std::mem::take(&mut first) {
                            pixels.fill(140);
                            Ok(true)
                        } else {
                            Err(io::ErrorKind::BrokenPipe.into())
                        }
                    })
                },
            );
            if has_frame {
                let saved = result.unwrap();
                assert_eq!(
                    saved.interruption.unwrap().kind(),
                    io::ErrorKind::BrokenPipe
                );
                assert!(saved.publication_error.is_none());
                assert!(path.0.is_file());
            } else {
                assert_eq!(result.unwrap_err().kind(), io::ErrorKind::BrokenPipe);
                assert!(!path.0.exists());
            }
        }
    }
}
