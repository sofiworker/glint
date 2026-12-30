//! Copies a bounded desktop rectangle from GDI into owned RGBA pixels.

use glint_core::image::DesktopRect;
use glint_media::PixelFrame;
use std::io;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HBITMAP, HDC,
    HGDIOBJ, ReleaseDC, SRCCOPY, SelectObject,
};

struct ScreenDc(HDC);

impl Drop for ScreenDc {
    fn drop(&mut self) {
        // SAFETY: GetDC(None) created this DC, and this guard is its sole owner.
        unsafe {
            ReleaseDC(None, self.0);
        }
    }
}

struct MemoryDc(HDC);

impl Drop for MemoryDc {
    fn drop(&mut self) {
        // SAFETY: CreateCompatibleDC created this DC, and this guard is its sole owner.
        unsafe {
            let _ = DeleteDC(self.0);
        }
    }
}

struct Bitmap(HBITMAP);

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: CreateCompatibleBitmap created the unshared GDI object owned here.
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}

struct SelectedBitmap(HDC, HGDIOBJ);

impl Drop for SelectedBitmap {
    fn drop(&mut self) {
        // SAFETY: This restores the object returned by SelectObject before the bitmap is deleted.
        unsafe {
            SelectObject(self.0, self.1);
        }
    }
}

/// Captures one bounded desktop rectangle, including negative virtual-screen coordinates.
///
/// The returned frame is top-down RGBA8. This performs one synchronous GDI readback and does not
/// save pixels, access the clipboard, or start a background recording session.
///
/// # Errors
/// Returns an error for an invalid rectangle, excessive dimensions, allocation failure, or a
/// failed GDI operation.
pub fn capture_desktop(bounds: DesktopRect) -> io::Result<PixelFrame> {
    let size = bounds.size();
    let width = i32::try_from(size.width.get()).map_err(|_| io::ErrorKind::FileTooLarge)?;
    let height = i32::try_from(size.height.get()).map_err(|_| io::ErrorKind::FileTooLarge)?;
    let mut frame = PixelFrame::allocate(size)?;

    // SAFETY: GetDC(None) obtains the desktop DC for this synchronous operation.
    let screen = unsafe { GetDC(None) };
    if screen.is_invalid() {
        return Err(io::Error::last_os_error());
    }
    let screen = ScreenDc(screen);
    // SAFETY: The returned memory DC is independently owned and released by MemoryDc.
    let memory = unsafe { CreateCompatibleDC(Some(screen.0)) };
    if memory.is_invalid() {
        return Err(io::Error::last_os_error());
    }
    let memory = MemoryDc(memory);
    // SAFETY: The compatible bitmap is independently owned and released by Bitmap.
    let bitmap = unsafe { CreateCompatibleBitmap(screen.0, width, height) };
    if bitmap.is_invalid() {
        return Err(io::Error::last_os_error());
    }
    let bitmap = Bitmap(bitmap);
    // SAFETY: Both DCs and the bitmap are live. The selected bitmap covers this positive,
    // PixelFrame-bounded rectangle, and the origin stays in signed desktop coordinates.
    let previous = unsafe { SelectObject(memory.0, bitmap.0.into()) };
    if previous.is_invalid() {
        return Err(io::Error::last_os_error());
    }
    let selected = SelectedBitmap(memory.0, previous);
    let (x, y) = bounds.origin();
    // SAFETY: Source and destination rectangles have equal positive dimensions. The screen DC
    // addresses the virtual desktop and permits negative coordinates for displays to its left.
    unsafe {
        BitBlt(
            memory.0,
            0,
            0,
            width,
            height,
            Some(screen.0),
            x,
            y,
            SRCCOPY | CAPTUREBLT,
        )
        .map_err(io::Error::other)?;
    }
    drop(selected);

    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: u32::try_from(frame.pixels().len())
                .map_err(|_| io::ErrorKind::FileTooLarge)?,
            ..BITMAPINFOHEADER::default()
        },
        ..BITMAPINFO::default()
    };
    let pixels = frame.pixels_mut();
    // SAFETY: The bitmap is no longer selected. The pixel allocation is writable, sized to the
    // checked image dimensions, and remains alive for this call.
    let copied = unsafe {
        GetDIBits(
            memory.0,
            bitmap.0,
            0,
            size.height.get(),
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        )
    };
    if copied != height {
        return Err(io::Error::other("GDI returned an incomplete desktop image"));
    }
    bgra_to_rgba8(pixels);
    Ok(frame)
}

fn bgra_to_rgba8(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_bgra_without_preserving_unused_alpha() {
        let mut pixels = [3, 2, 1, 0, 11, 22, 33, 255];
        bgra_to_rgba8(&mut pixels);
        assert_eq!(pixels, [1, 2, 3, 255, 33, 22, 11, 255]);
    }

    #[test]
    fn rejects_a_frame_over_the_pixel_budget_before_reading_the_desktop() {
        let bounds = DesktopRect::new(0, 0, 8193, 8192).unwrap();
        let result = capture_desktop(bounds);
        assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::FileTooLarge));
    }
}
