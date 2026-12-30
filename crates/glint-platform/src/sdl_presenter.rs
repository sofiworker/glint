//! SDL media presentation for the first CPU-backed surface.

use glint_core::image::{CropRect, PixelSize};
use glint_media::{
    FrameView, PixelFrame, PixelLayout,
    video::{Planes, VideoFrame},
};
use sdl3::{
    pixels::{Color, Palette, PixelFormat},
    render::{SurfaceCanvas, Texture},
    surface::Surface,
};
use std::io;

/// A software renderer for a viewer's offscreen straight-alpha RGBA surface.
/// Create, use and drop it on the application's main thread.
pub struct SdlPresenter {
    canvas: Option<SurfaceCanvas<'static>>,
    size: PixelSize,
}

impl SdlPresenter {
    /// Configures a software presenter. A retained SDL target is needed only
    /// for borrowed paints. Still views supply their own cache allocation.
    ///
    /// # Errors
    /// Rejects targets over the frame budget.
    pub fn new(size: PixelSize) -> io::Result<Self> {
        Self::validate_size(size)?;
        Ok(Self { canvas: None, size })
    }

    fn validate_size(size: PixelSize) -> io::Result<()> {
        let count = u64::from(size.width.get()) * u64::from(size.height.get());
        if count > PixelFrame::MAX_PIXELS as u64 {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        Ok(())
    }

    /// Returns the physical target size.
    #[must_use]
    pub fn size(&self) -> PixelSize {
        self.size
    }

    fn target(&mut self, size: PixelSize) -> io::Result<&mut SurfaceCanvas<'static>> {
        if size != self.size || self.canvas.is_none() {
            Self::validate_size(size)?;
            let surface = Surface::new(size.width.get(), size.height.get(), PixelFormat::RGBA32)
                .map_err(io::Error::other)?;
            self.canvas = Some(SurfaceCanvas::from_surface(surface).map_err(io::Error::other)?);
            self.size = size;
        }
        Ok(self.canvas.as_mut().expect("target was allocated above"))
    }

    /// Renders one packed frame and returns an independent RGBA8 view for CPUI.
    ///
    /// # Errors
    /// Returns `Unsupported` for layouts not yet implemented by this presenter,
    /// or an I/O error for invalid dimensions, allocation, SDL surface creation,
    /// texture creation or presentation failure.
    pub fn render(&mut self, frame: FrameView<'_>) -> io::Result<PixelFrame> {
        self.render_region(
            frame,
            CropRect {
                x: 0,
                y: 0,
                size: frame.size(),
            },
        )
    }

    /// Uploads only a source-resolution rectangle and returns its RGBA8 view.
    /// The input remains borrowed for this call, including on failure.
    ///
    /// # Errors
    /// Rejects out-of-bounds rectangles and reports the same errors as [`Self::render`].
    pub fn render_region(
        &mut self,
        frame: FrameView<'_>,
        region: CropRect,
    ) -> io::Result<PixelFrame> {
        if !region.fits_within(frame.size()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let (format, channels) = match frame.layout() {
            PixelLayout::Gray8 => (PixelFormat::INDEX8, 1),
            PixelLayout::Rgb8 => (PixelFormat::RGB24, 3),
            PixelLayout::Rgba8 => (PixelFormat::RGBA32, 4),
            _ => return Err(io::ErrorKind::Unsupported.into()),
        };
        let width = region.size.width.get();
        let height = region.size.height.get();
        // SDL writes the actual display cache. The renderer and its texture
        // are destroyed before the exclusive cache borrow ends.
        let mut view = PixelFrame::allocate(region.size)?;
        let target = Surface::from_data(
            view.pixels_mut(),
            width,
            height,
            width * 4,
            PixelFormat::RGBA32,
        )
        .map_err(io::Error::other)?;
        let mut canvas = SurfaceCanvas::from_surface(target).map_err(io::Error::other)?;
        // FrameView is packed and validated within the frame byte budget. The
        // contained rectangle may end exactly at the last byte of the source.
        let stride = frame.stride();
        let offset = region.y as usize * stride + region.x as usize * channels;
        let required = (height as usize - 1) * stride + width as usize * channels;
        let bytes = &frame.pixels()[offset..offset + required];
        let creator = canvas.texture_creator();
        let mut texture = if frame.layout() == PixelLayout::Gray8 {
            // Only indexed input needs a palette-bearing mutable SDL surface.
            let mut upload = Vec::new();
            upload
                .try_reserve_exact(width as usize * height as usize)
                .map_err(io::Error::other)?;
            for row in bytes.chunks(stride) {
                upload.extend_from_slice(&row[..width as usize]);
            }
            let mut surface = Surface::from_data(&mut upload, width, height, width, format)
                .map_err(io::Error::other)?;
            let colors: [Color; 256] =
                std::array::from_fn(|value| Color::RGB(value as u8, value as u8, value as u8));
            let palette = Palette::with_colors(&colors).map_err(io::Error::other)?;
            surface.set_palette(&palette).map_err(io::Error::other)?;
            creator
                .create_texture_from_surface(&surface)
                .map_err(io::Error::other)?
        } else {
            let mut texture = creator
                .create_texture_static(format, width, height)
                .map_err(io::Error::other)?;
            texture
                .update(None, bytes, stride)
                .map_err(io::Error::other)?;
            texture
        };
        Self::submit(&mut canvas, &mut texture)?;
        drop(texture);
        drop(creator);
        drop(canvas);
        self.canvas = None;
        self.size = region.size;
        Ok(view)
    }

    /// Uploads one I420 or NV12 frame to the same software renderer as still
    /// images. The next paint may borrow the target through [`Self::with_rgba`].
    ///
    /// # Errors
    /// Returns errors for SDL target, texture, upload or render failures.
    pub fn present_video(&mut self, frame: &VideoFrame) -> io::Result<()> {
        let size = frame.size();
        let canvas = self.target(size)?;
        let creator = canvas.texture_creator();
        let create = |format| {
            creator
                .create_texture_streaming(format, size.width.get(), size.height.get())
                .map_err(io::Error::other)
        };
        let mut texture = match frame.planes() {
            Planes::I420([(y, ys), (u, us), (v, vs)]) => {
                let mut texture = create(PixelFormat::IYUV)?;
                texture
                    .update_yuv(None, y, ys, u, us, v, vs)
                    .map_err(io::Error::other)?;
                texture
            }
            Planes::Nv12 { y, uv, pitch } => {
                let texture = create(PixelFormat::NV12)?;
                let pitch = i32::try_from(pitch).map_err(|_| io::ErrorKind::InvalidData)?;
                // SAFETY: The texture dimensions match the validated even-sized
                // frame. Y and UV cover pitch * height and pitch * height / 2
                // bytes respectively. SDL reads both during this call only.
                if !unsafe {
                    sdl3::sys::render::SDL_UpdateNVTexture(
                        texture.raw(),
                        std::ptr::null(),
                        y.as_ptr(),
                        pitch,
                        uv.as_ptr(),
                        pitch,
                    )
                } {
                    return Err(io::Error::other(sdl3::get_error()));
                }
                texture
            }
        };
        Self::submit(canvas, &mut texture)
    }

    fn submit(canvas: &mut SurfaceCanvas<'_>, texture: &mut Texture<'_>) -> io::Result<()> {
        // Overwrite every channel. Only the final compositor blends straight
        // alpha over the checkerboard, including when reusing an opaque target.
        // SAFETY: The texture belongs to this live renderer on the owner thread.
        // The safe setter panics on failure, so propagate the SDL status directly.
        if !unsafe {
            sdl3::sys::render::SDL_SetTextureBlendMode(
                texture.raw(),
                sdl3::sys::blendmode::SDL_BLENDMODE_NONE,
            )
        } {
            return Err(io::Error::other(sdl3::get_error()));
        }
        canvas.copy(texture, None, None).map_err(io::Error::other)?;
        // The binding's flush_renderer panics on failure. Return the SDL error
        // instead so the viewer can keep its CPU fallback.
        // SAFETY: The main thread owns the live canvas and texture for this
        // synchronous flush. No borrow of the surface pixels overlaps the call.
        if !unsafe { sdl3::sys::render::SDL_FlushRenderer(canvas.raw()) } {
            return Err(io::Error::other(sdl3::get_error()));
        }
        Ok(())
    }

    /// Borrows tightly packed, flushed RGBA pixels for one synchronous host paint.
    ///
    /// # Errors
    /// Rejects an unexpected pitch or an inaccessible software surface.
    pub fn with_rgba(&mut self, paint: impl FnOnce(PixelSize, &[u8])) -> io::Result<()> {
        let surface = self
            .canvas
            .as_ref()
            .ok_or(io::ErrorKind::NotConnected)?
            .surface();
        let row_bytes = self.size.width.get() as usize * 4;
        if surface.pitch() as usize != row_bytes {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // The binding's with_lock panics on failure. Keep failure recoverable.
        let raw = surface.raw();
        // SAFETY: The presenter exclusively borrows its own live software
        // target until the callback finishes and all pending draws are flushed.
        if !unsafe { sdl3::sys::surface::SDL_LockSurface(raw) } {
            return Err(io::Error::other(sdl3::get_error()));
        }
        struct Unlock(*mut sdl3::sys::surface::SDL_Surface);
        impl Drop for Unlock {
            fn drop(&mut self) {
                // SAFETY: The guard stays inside the exclusive surface borrow
                // and balances one successful SDL_LockSurface call.
                unsafe { sdl3::sys::surface::SDL_UnlockSurface(self.0) }
            }
        }
        let _lock = Unlock(raw);
        // SAFETY: A locked RGBA32 target owns pitch * height readable bytes
        // within the allocation budget. The callback cannot retain the slice.
        let bytes = unsafe {
            std::slice::from_raw_parts(
                (*raw).pixels.cast::<u8>(),
                row_bytes * self.size.height.get() as usize,
            )
        };
        paint(self.size, bytes);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glint_media::PixelFrame;

    #[test]
    fn rejects_invalid_requests_without_replacing_the_target() {
        let size = PixelSize::new(2, 1).unwrap();
        let mut presenter = SdlPresenter::new(size).unwrap();
        let larger = PixelSize::new(3, 2).unwrap();
        let unsupported =
            PixelFrame::from_packed(larger, PixelLayout::Gray16, vec![0; 12]).unwrap();
        assert_eq!(
            presenter.render(unsupported.view()).err().unwrap().kind(),
            io::ErrorKind::Unsupported
        );
        let invalid = CropRect {
            x: u32::MAX,
            y: 0,
            size: larger,
        };
        let frame = PixelFrame::allocate(larger).unwrap();
        assert_eq!(
            presenter
                .render_region(frame.view(), invalid)
                .err()
                .unwrap()
                .kind(),
            io::ErrorKind::InvalidInput
        );
        let enormous = PixelSize::new(u32::MAX, u32::MAX).unwrap();
        assert_eq!(
            presenter.target(enormous).err().unwrap().kind(),
            io::ErrorKind::FileTooLarge
        );
        assert_eq!(presenter.size(), size);
        assert_eq!(presenter.render(frame.view()).unwrap().size(), larger);
    }

    #[test]
    fn crops_odd_width_rows_through_the_last_pixel_and_preserves_straight_alpha() {
        let size = PixelSize::new(5, 3).unwrap();
        let region = CropRect {
            x: 2,
            y: 1,
            size: PixelSize::new(3, 2).unwrap(),
        };
        let mut presenter = SdlPresenter::new(size).unwrap();
        for layout in [PixelLayout::Gray8, PixelLayout::Rgb8, PixelLayout::Rgba8] {
            let mut bytes = Vec::new();
            for i in 0..15u8 {
                bytes.push(255 - i);
                if layout != PixelLayout::Gray8 {
                    bytes.extend_from_slice(&[37, 91 + i]);
                }
                if layout == PixelLayout::Rgba8 {
                    bytes.push([0, 1, 127, 128, 254, 255][i as usize % 6]);
                }
            }
            let input = PixelFrame::from_packed(size, layout, bytes.clone()).unwrap();
            let expected = input.display_region(size, region, &|| false).unwrap();
            let actual = presenter.render_region(input.view(), region).unwrap();
            assert_eq!(presenter.size(), region.size);
            assert_eq!(actual.size(), region.size);
            assert_eq!(actual.rgba8().unwrap(), expected.pixels());
            assert_eq!(input.pixels(), bytes);
        }
    }

    #[test]
    fn a_transparent_frame_replaces_opaque_pixels_without_changing_earlier_views() {
        let size = PixelSize::new(16, 16).unwrap();
        let mut presenter = SdlPresenter::new(size).unwrap();
        let opaque = PixelFrame::from_pixels(size, vec![255; 16 * 16 * 4]).unwrap();
        let first = presenter.render(opaque.view()).unwrap();
        let ramp = (0..=255).flat_map(|a| [255, 37, 119, a]).collect();
        let alpha = PixelFrame::from_pixels(size, ramp).unwrap();
        let second = presenter.render(alpha.view()).unwrap();
        assert_eq!(second.pixels(), alpha.pixels());
        assert_eq!(first.pixels(), opaque.pixels());
    }

    #[test]
    fn renders_the_three_initial_layouts_to_rgba8_for_the_visible_bridge() {
        let size = PixelSize::new(2, 1).expect("test dimensions are nonzero");
        let mut presenter = SdlPresenter::new(size).expect("SDL software presenter is available");
        for (layout, pixels, expected) in [
            (
                PixelLayout::Gray8,
                vec![12, 34],
                vec![12, 12, 12, 255, 34, 34, 34, 255],
            ),
            (
                PixelLayout::Rgb8,
                vec![1, 2, 3, 4, 5, 6],
                vec![1, 2, 3, 255, 4, 5, 6, 255],
            ),
            (
                PixelLayout::Rgba8,
                vec![1, 2, 3, 255, 4, 5, 6, 128],
                vec![1, 2, 3, 255, 4, 5, 6, 128],
            ),
        ] {
            let frame = PixelFrame::from_packed(size, layout, pixels).expect("valid test frame");
            let rendered = presenter
                .render(frame.view())
                .expect("SDL should render the frame");
            assert_eq!(rendered.pixels(), expected);
        }
    }
}
