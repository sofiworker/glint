//! Bounded, CPU-owned 8-bit 4:2:0 frames shared by the video providers and SDL.

use crate::PixelFrame;
use glint_core::image::{CropRect, DesktopRect, PixelSize};
use std::{io, time::Duration};

#[cfg(feature = "video")]
mod oxide;
#[cfg(feature = "video")]
pub use oxide::{decode, decode_from};

/// File picker hints for local clips. Decoder support depends on the contained streams.
pub const EXTENSIONS: &[&str] = &["mp4", "m4v", "mov", "mkv", "webm", "avi", "ogv", "wmv"];

const MAX_PIXELS: u64 = 4096 * 2160;
const MAX_BYTES: usize = 16 * 1024 * 1024;

/// Validates the common video allocation budget before requesting a decoder.
///
/// # Errors
/// Rejects zero or odd dimensions and frames larger than the 4K budget.
pub fn dimensions(width: u32, height: u32) -> io::Result<PixelSize> {
    let size = PixelSize::new(width, height).ok_or(io::ErrorKind::InvalidData)?;
    if u64::from(width) * u64::from(height) > MAX_PIXELS || width.max(height) > 8192 {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    if !width.is_multiple_of(2) || !height.is_multiple_of(2) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    Ok(size)
}

/// Returns the silent recorder's even output dimensions. One zero-filled row
/// or column can be added on the bottom or right, outside the selected pixels.
///
/// # Errors
/// Rejects crops outside one monitor, oversized monitors, sides outside
/// 64..=4096 pixels, and output over the shared video budget.
pub fn recording_size(bounds: DesktopRect, area: DesktopRect) -> io::Result<PixelSize> {
    let size = area.size();
    let (w, h) = (size.width.get(), size.height.get());
    let screen = bounds.size();
    if bounds.intersection(area) != Some(area)
        || w.min(h) < 64
        || w.max(h) > 4096
        || u64::from(screen.width.get()) * u64::from(screen.height.get()) > 33_554_432
    {
        return Err(io::ErrorKind::Unsupported.into());
    }
    dimensions(w.next_multiple_of(2), h.next_multiple_of(2))
}

/// One frame with presentation time relative to the start of the clip.
pub struct VideoFrame {
    size: PixelSize,
    position: Duration,
    data: Storage,
}

enum Storage {
    #[cfg(feature = "video")]
    I420([(Vec<u8>, usize); 3]),
    Nv12(Vec<u8>, usize),
}

/// Borrowed planes with positive byte pitches. Each plane includes final row padding.
pub enum Planes<'a> {
    /// Separate Y, U and V planes.
    I420([(&'a [u8], usize); 3]),
    /// Luma and interleaved UV with the same row pitch.
    Nv12 {
        y: &'a [u8],
        uv: &'a [u8],
        pitch: usize,
    },
}

impl VideoFrame {
    /// Copies one NV12 sample out of a temporary decoder mapping.
    ///
    /// # Errors
    /// Rejects invalid dimensions, short or excessive pitches and truncated chroma.
    pub fn nv12(
        size: PixelSize,
        position: Duration,
        bytes: &[u8],
        pitch: usize,
    ) -> io::Result<Self> {
        dimensions(size.width.get(), size.height.get())?;
        let height = size.height.get() as usize;
        let len = plane_len(size.width.get() as usize, height + height / 2, pitch)?;
        let sample = bytes.get(..len).ok_or(io::ErrorKind::InvalidData)?;
        let mut copy = Vec::new();
        copy.try_reserve_exact(len).map_err(io::Error::other)?;
        copy.extend_from_slice(sample);
        Ok(Self {
            size,
            position,
            data: Storage::Nv12(copy, pitch),
        })
    }

    /// Copies an even-aligned visible area from a decoder's padded NV12 surface.
    /// The chroma plane starts after all coded luma rows, including hidden rows.
    ///
    /// # Errors
    /// Rejects misaligned or out-of-bounds areas and invalid NV12 storage.
    pub fn nv12_region(
        coded: PixelSize,
        area: CropRect,
        position: Duration,
        bytes: &[u8],
        pitch: usize,
    ) -> io::Result<Self> {
        if !area.fits_within(coded) || (area.x | area.y) & 1 != 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if area.size == coded {
            return Self::nv12(coded, position, bytes, pitch);
        }
        dimensions(coded.width.get(), coded.height.get())?;
        let size = dimensions(area.size.width.get(), area.size.height.get())?;
        let rows = coded.height.get() as usize;
        let len = plane_len(coded.width.get() as usize, rows + rows / 2, pitch)?;
        let sample = bytes.get(..len).ok_or(io::ErrorKind::InvalidData)?;
        let (width, height) = (size.width.get() as usize, size.height.get() as usize);
        let mut copy = Vec::new();
        copy.try_reserve_exact(width * (height + height / 2))
            .map_err(io::Error::other)?;
        let y = area.y as usize;
        for row in (y..y + height).chain(rows + y / 2..rows + (y + height) / 2) {
            let start = row * pitch + area.x as usize;
            copy.extend_from_slice(&sample[start..start + width]);
        }
        Ok(Self {
            size,
            position,
            data: Storage::Nv12(copy, width),
        })
    }

    /// Returns the visible frame dimensions in pixels.
    #[must_use]
    pub fn size(&self) -> PixelSize {
        self.size
    }

    /// Returns the time at which the player should display this frame.
    #[must_use]
    pub fn position(&self) -> Duration {
        self.position
    }

    /// Borrows the validated planes for a synchronous upload.
    #[must_use]
    pub fn planes(&self) -> Planes<'_> {
        match &self.data {
            #[cfg(feature = "video")]
            Storage::I420(planes) => {
                Planes::I420(planes.each_ref().map(|(p, stride)| (p.as_slice(), *stride)))
            }
            Storage::Nv12(bytes, pitch) => {
                let (y, uv) = bytes.split_at(*pitch * self.size.height.get() as usize);
                Planes::Nv12 {
                    y,
                    uv,
                    pitch: *pitch,
                }
            }
        }
    }

    /// Converts the validated YUV frame to a straight-alpha RGBA8 frame.
    ///
    /// This is the renderer-independent recovery path. It uses the same
    /// BT.601 limited-range interpretation as SDL's default YUV colorspace,
    /// keeps the source frame unchanged and allocates one bounded display
    /// buffer.
    ///
    /// # Errors
    /// Returns an allocation or frame-size error when the RGBA display buffer
    /// cannot be created.
    pub fn to_rgba8(&self) -> io::Result<PixelFrame> {
        self.to_rgba8_cancellable(&|| false)
    }

    /// Converts a frame while checking cancellation between output rows.
    ///
    /// # Errors
    /// Returns `Interrupted` when cancelled, or an allocation and frame-size
    /// error when the RGBA display buffer cannot be created.
    pub fn to_rgba8_cancellable(&self, cancelled: &dyn Fn() -> bool) -> io::Result<PixelFrame> {
        let mut output = PixelFrame::allocate(self.size)?;
        let width = self.size.width.get() as usize;
        let height = self.size.height.get() as usize;
        #[cfg(feature = "video")]
        if let Planes::I420([(y, y_pitch), (u, u_pitch), (v, v_pitch)]) = self.planes() {
            for row in 0..height {
                check_cancelled(cancelled)?;
                let y_row = &y[row * y_pitch..];
                let u_row = &u[(row / 2) * u_pitch..];
                let v_row = &v[(row / 2) * v_pitch..];
                let output_row = &mut output.pixels_mut()[row * width * 4..][..width * 4];
                for x in 0..width {
                    let pixel = yuv_to_rgba(y_row[x], u_row[x / 2], v_row[x / 2]);
                    output_row[x * 4..x * 4 + 4].copy_from_slice(&pixel);
                }
            }
            return Ok(output);
        }
        let Planes::Nv12 { y, uv, pitch } = self.planes() else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        for row in 0..height {
            check_cancelled(cancelled)?;
            let y_row = &y[row * pitch..];
            let uv_row = &uv[(row / 2) * pitch..];
            let output_row = &mut output.pixels_mut()[row * width * 4..][..width * 4];
            for x in 0..width {
                let chroma = (x / 2) * 2;
                let pixel = yuv_to_rgba(y_row[x], uv_row[chroma], uv_row[chroma + 1]);
                output_row[x * 4..x * 4 + 4].copy_from_slice(&pixel);
            }
        }
        Ok(output)
    }
}

fn yuv_to_rgba(y: u8, u: u8, v: u8) -> [u8; 4] {
    // BT.601 limited-range integer conversion. The 8-bit coefficients match
    // the SDL software renderer's default YUV colorspace and avoid per-pixel
    // floating-point state in the recovery path.
    let c = i32::from(y) - 16;
    let d = i32::from(u) - 128;
    let e = i32::from(v) - 128;
    let red = (298 * c + 409 * e + 128) >> 8;
    let green = (298 * c - 100 * d - 208 * e + 128) >> 8;
    let blue = (298 * c + 516 * d + 128) >> 8;
    [clip(red), clip(green), clip(blue), 255]
}

fn clip(value: i32) -> u8 {
    value.clamp(0, 255) as u8
}

fn check_cancelled(cancelled: &dyn Fn() -> bool) -> io::Result<()> {
    if cancelled() {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        Ok(())
    }
}

fn plane_len(width: usize, rows: usize, pitch: usize) -> io::Result<usize> {
    if pitch < width {
        return Err(io::ErrorKind::InvalidData.into());
    }
    pitch
        .checked_mul(rows)
        .filter(|&n| n <= MAX_BYTES)
        .ok_or_else(|| io::ErrorKind::FileTooLarge.into())
}

/// Normalizes signed presentation timestamps and substitutes the nominal frame
/// period for missing, reversed, duplicate or discontinuous timestamps.
pub struct Timeline {
    seconds_per_tick: f64,
    period: Duration,
    last: Option<i64>,
    position: Option<Duration>,
}

impl Timeline {
    /// Uses 30 fps when a stream does not declare a usable frame rate.
    #[must_use]
    pub fn new(seconds_per_tick: f64, fps: f64) -> Self {
        let rate = if (1.0..=240.0).contains(&fps) {
            fps
        } else {
            30.0
        };
        Self {
            seconds_per_tick,
            period: Duration::from_secs_f64(1.0 / rate),
            last: None,
            position: None,
        }
    }

    /// Maps the first frame to zero. Gaps over two seconds are discontinuities.
    pub fn advance(&mut self, pts: Option<i64>) -> Duration {
        let delta = pts
            .zip(self.last)
            .and_then(|(now, prev)| now.checked_sub(prev))
            .filter(|&ticks| ticks > 0)
            .map(|ticks| ticks as f64 * self.seconds_per_tick)
            .filter(|s| (0.001..=2.0).contains(s))
            .map(Duration::from_secs_f64)
            .unwrap_or(self.period);
        self.last = pts;
        let position = self
            .position
            .map_or(Duration::ZERO, |p| p.saturating_add(delta));
        self.position = Some(position);
        position
    }

    /// Anchors the next frame at a known presentation position after a seek.
    ///
    /// The position is stored one nominal period before the first frame so the
    /// next call to [`Self::advance`] returns the requested frame position while
    /// later frames continue from their timestamps.
    pub fn anchor(&mut self, position: Duration, pts: Option<i64>) {
        self.last = pts;
        self.position = Some(position.saturating_sub(self.period));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_pads_instead_of_expanding_a_negative_monitor_selection() {
        let bounds = DesktopRect::new(-4096, -100, 4096, 2160).unwrap();
        let area = DesktopRect::new(-319, 0, 319, 179).unwrap();
        assert_eq!(
            recording_size(bounds, area).unwrap(),
            dimensions(320, 180).unwrap()
        );
        assert_eq!(recording_size(bounds, bounds).unwrap(), bounds.size());
        for area in [
            DesktopRect::new(-319, 0, 320, 180),
            DesktopRect::new(-319, 0, 63, 180),
        ] {
            assert!(recording_size(bounds, area.unwrap()).is_err());
        }
    }

    #[test]
    fn padded_decoder_surfaces_crop_both_planes_at_the_coded_stride() {
        let coded = dimensions(6, 6).unwrap();
        let area = CropRect {
            x: 2,
            y: 2,
            size: dimensions(2, 2).unwrap(),
        };
        let data: Vec<_> = (0..72).collect();
        let copy =
            |area, bytes: &[u8]| VideoFrame::nv12_region(coded, area, Duration::ZERO, bytes, 8);
        let frame = copy(area, &data).unwrap();
        assert!(matches!(
            frame.planes(),
            Planes::Nv12 {
                y: [18, 19, 26, 27],
                uv: [58, 59],
                pitch: 2
            }
        ));
        assert!(copy(area, &data[..71]).is_err());
        assert!(copy(CropRect { x: 1, ..area }, &data).is_err());
        assert!(copy(CropRect { y: 6, ..area }, &data).is_err());
    }

    #[test]
    fn rejects_invalid_geometry_and_short_nv12_chroma_before_copy() {
        assert!(dimensions(0, 2).is_err());
        assert!(dimensions(3, 2).is_err());
        assert!(dimensions(u32::MAX, u32::MAX).is_err());
        let size = dimensions(4, 2).unwrap();
        for pitch in [0, 3, 6, usize::MAX] {
            assert!(VideoFrame::nv12(size, Duration::ZERO, &[0; 17], pitch).is_err());
        }
        let frame = VideoFrame::nv12(size, Duration::ZERO, &[7; 18], 6).unwrap();
        let Planes::Nv12 { y, uv, pitch } = frame.planes() else {
            panic!()
        };
        assert_eq!((y.len(), uv.len(), pitch), (12, 6, 6));
    }

    #[cfg(feature = "video")]
    #[test]
    fn converts_i420_and_nv12_with_padded_rows_for_cpu_recovery() {
        let size = dimensions(4, 2).unwrap();
        let i420 = VideoFrame {
            size,
            position: Duration::ZERO,
            data: Storage::I420([
                (vec![16, 235, 16, 235, 9, 9, 235, 16, 235, 16, 9, 9], 6),
                (vec![128, 128, 7], 3),
                (vec![128, 128, 7], 3),
            ]),
        };
        let nv12 = VideoFrame::nv12(
            size,
            Duration::ZERO,
            &[
                16, 235, 16, 235, 9, 9, 235, 16, 235, 16, 9, 9, 128, 128, 128, 128, 7, 7,
            ],
            6,
        )
        .unwrap();
        let expected: Vec<u8> = [
            [0, 0, 0, 255],
            [255, 255, 255, 255],
            [0, 0, 0, 255],
            [255, 255, 255, 255],
            [255, 255, 255, 255],
            [0, 0, 0, 255],
            [255, 255, 255, 255],
            [0, 0, 0, 255],
        ]
        .into_iter()
        .flatten()
        .collect();
        assert_eq!(i420.to_rgba8().unwrap().pixels(), expected);
        assert_eq!(nv12.to_rgba8().unwrap().pixels(), expected);
    }

    #[test]
    fn cpu_recovery_conversion_checks_cancellation_between_rows() {
        let frame =
            VideoFrame::nv12(dimensions(2, 4).unwrap(), Duration::ZERO, &[128; 12], 2).unwrap();
        let checks = std::cell::Cell::new(0);
        let result = frame.to_rgba8_cancellable(&|| {
            checks.set(checks.get() + 1);
            checks.get() == 2
        });
        assert!(result.is_err_and(|error| error.kind() == io::ErrorKind::Interrupted));
    }

    #[test]
    fn normalizes_negative_start_variable_rate_and_bad_timestamps() {
        let mut clock = Timeline::new(0.001, 25.);
        let times = [
            Some(-100),
            Some(-65),
            Some(-20),
            None,
            Some(123),
            Some(123),
            Some(i64::MIN),
            Some(i64::MAX),
            Some(0),
            Some(60000),
        ];
        assert_eq!(
            times.map(|pts| clock.advance(pts).as_millis()),
            [0, 35, 80, 120, 160, 200, 240, 280, 320, 360]
        );
    }

    #[test]
    fn anchors_the_first_frame_after_a_seek() {
        let mut clock = Timeline::new(0.001, 25.);
        clock.anchor(Duration::from_secs(2), Some(2_000));
        assert_eq!(clock.advance(Some(2_000)), Duration::from_secs(2));
        assert_eq!(clock.advance(Some(2_040)), Duration::from_millis(2040));
    }
}
