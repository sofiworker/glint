//! Immediate, acknowledged clipboard publication for a flattened screenshot.

use glint_media::PixelFrame;
use std::{io, mem, thread, time::Duration};
use windows::{
    Win32::{
        Foundation::{ERROR_SUCCESS, GlobalFree, HANDLE, HGLOBAL, HWND, SetLastError},
        Graphics::Gdi::{BI_BITFIELDS, BITMAPV5HEADER, LCS_GM_IMAGES},
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW,
                SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GMEM_ZEROINIT, GlobalAlloc, GlobalLock, GlobalUnlock},
            Ole::CF_DIBV5,
        },
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE},
    },
    core::{PCWSTR, w},
};

/// Publishes an opaque, flattened RGBA8 screenshot as PNG and a Windows bitmap.
/// Call on a worker. This prepares both formats before opening the clipboard and
/// briefly retries contention. The old clipboard survives a failure to open it.
///
/// # Errors
/// Reports invalid pixels, encoding or allocation failures, a busy clipboard, or a
/// Windows write failure. After clearing the clipboard, a partial write can leave
/// only the first format available. The caller should retain the selection for retry.
pub fn copy_screenshot(image: &PixelFrame) -> io::Result<()> {
    let (png, bitmap) = prepare(image)?;
    // SAFETY: The static format name is terminated and valid for the call.
    let format = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    if format == 0 {
        return Err(io::Error::last_os_error());
    }
    let owner = Owner::new()?;
    let clipboard = Clipboard::open(&owner)?;
    // SAFETY: The calling thread owns the open clipboard and a live owner window.
    unsafe { EmptyClipboard() }.map_err(io::Error::other)?;
    png.publish(format)?;
    bitmap.publish(CF_DIBV5.0.into())?;
    clipboard.close()
}

fn prepare(image: &PixelFrame) -> io::Result<(Block, Block)> {
    let rgba = image
        .rgba8()
        .filter(|_| image.is_known_opaque())
        .ok_or(io::ErrorKind::InvalidInput)?;
    let png = {
        let mut bytes = Vec::new();
        glint_media::encode_png(&mut bytes, image)?;
        Block::new(bytes.len(), |out| out.copy_from_slice(&bytes))?
    };
    let size = image.size();
    let bitmap = bitmap(size.width.get(), size.height.get(), rgba)?;
    Ok((png, bitmap))
}

// Write the DIB directly into transferable storage. There is no extra RGBA decode.
fn bitmap(width: u32, height: u32, rgba: &[u8]) -> io::Result<Block> {
    const HEADER: usize = size_of::<BITMAPV5HEADER>();
    let stride = (width as usize)
        .checked_mul(4)
        .ok_or(io::ErrorKind::InvalidInput)?;
    if stride == 0
        || height == 0
        || stride.checked_mul(height as usize) != Some(rgba.len())
        || rgba.len() > PixelFrame::MAX_PIXELS * 4
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let header = BITMAPV5HEADER {
        bV5Size: HEADER as u32,
        bV5Width: width as i32,
        bV5Height: height as i32,
        bV5Planes: 1,
        bV5BitCount: 32,
        bV5Compression: BI_BITFIELDS,
        bV5SizeImage: rgba.len() as u32,
        bV5RedMask: 0x00ff_0000,
        bV5GreenMask: 0x0000_ff00,
        bV5BlueMask: 0x0000_00ff,
        bV5AlphaMask: 0xff00_0000,
        bV5CSType: u32::from_be_bytes(*b"sRGB"),
        bV5Intent: LCS_GM_IMAGES as u32,
        ..Default::default()
    };
    Block::new(HEADER + rgba.len(), |out| {
        // SAFETY: The first HEADER bytes belong exclusively to this initialized
        // buffer. BITMAPV5HEADER has no padding and needs no aligned destination.
        unsafe {
            out.as_mut_ptr()
                .cast::<BITMAPV5HEADER>()
                .write_unaligned(header)
        };
        for (src, dst) in rgba
            .chunks_exact(stride)
            .rev()
            .zip(out[HEADER..].chunks_exact_mut(stride))
        {
            for (&[r, g, b, a], target) in src
                .as_chunks::<4>()
                .0
                .iter()
                .zip(dst.as_chunks_mut::<4>().0)
            {
                *target = [b, g, r, a];
            }
        }
    })
}

struct Block(HGLOBAL);

impl Block {
    fn new(len: usize, fill: impl FnOnce(&mut [u8])) -> io::Result<Self> {
        if len == 0 || len > isize::MAX as usize {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // SAFETY: The nonempty movable block is initialized, including any tail slack.
        let block = Self(
            unsafe { GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, len) }.map_err(io::Error::other)?,
        );
        // SAFETY: The block is newly allocated and privately owned.
        let ptr = unsafe { GlobalLock(block.0) };
        if ptr.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: The lock keeps all len zeroed bytes valid and uniquely writable
        // through this callback. The borrow ends before GlobalUnlock.
        fill(unsafe { std::slice::from_raw_parts_mut(ptr.cast(), len) });
        // SAFETY: Release our only lock. A zero return with ERROR_SUCCESS means the
        // final lock was released, which the BOOL projection represents as Err(0).
        let unlock = unsafe {
            SetLastError(ERROR_SUCCESS);
            GlobalUnlock(block.0)
        };
        if let Err(error) = unlock
            && error.code().is_err()
        {
            return Err(io::Error::other(error));
        }
        Ok(block)
    }

    fn publish(self, format: u32) -> io::Result<()> {
        // SAFETY: The block is unlocked and contains the complete data for this
        // format. On success Windows takes ownership, including on later failure.
        unsafe { SetClipboardData(format, Some(HANDLE(self.0.0))) }.map_err(io::Error::other)?;
        mem::forget(self);
        Ok(())
    }
}

impl Drop for Block {
    fn drop(&mut self) {
        // SAFETY: Only blocks that Windows never accepted reach this destructor.
        // GlobalFree returns NULL on success, projected as an error by windows-rs.
        if unsafe { GlobalFree(Some(self.0)) }.is_ok() {
            eprintln!("Glint clipboard memory release failed");
        }
    }
}

// EmptyClipboard requires a real owner. Keep it local to the worker for this
// immediate write, with no delayed rendering or cross-thread window handles.
struct Owner(HWND);

impl Owner {
    fn new() -> io::Result<Self> {
        // SAFETY: STATIC is a built-in class. This message-only window has no
        // user data and is created and destroyed on the calling thread.
        unsafe {
            CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                PCWSTR::null(),
                Default::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .map(Self)
        .map_err(io::Error::other)
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        // SAFETY: This thread owns the window and the clipboard guard is gone.
        if unsafe { DestroyWindow(self.0) }.is_err() {
            eprintln!("Glint clipboard window cleanup failed");
        }
    }
}

fn open_with_retry(
    mut open: impl FnMut() -> windows::core::Result<()>,
    mut sleep: impl FnMut(Duration),
) -> io::Result<()> {
    let mut backoff = [10, 20, 40, 80].into_iter();
    while let Err(error) = open() {
        let Some(delay) = backoff.next() else {
            return Err(io::Error::new(io::ErrorKind::ResourceBusy, error));
        };
        sleep(Duration::from_millis(delay));
    }
    Ok(())
}

struct Clipboard<'a> {
    _owner: &'a Owner,
}

impl<'a> Clipboard<'a> {
    fn open(owner: &'a Owner) -> io::Result<Self> {
        open_with_retry(
            || {
                // SAFETY: owner remains on this thread until the guard closes.
                unsafe { OpenClipboard(Some(owner.0)) }
            },
            thread::sleep,
        )?;
        Ok(Self { _owner: owner })
    }

    fn close(self) -> io::Result<()> {
        // SAFETY: This thread opened the clipboard. Retry cleanup in Drop on error.
        unsafe { CloseClipboard() }.map_err(io::Error::other)?;
        mem::forget(self);
        Ok(())
    }
}

impl Drop for Clipboard<'_> {
    fn drop(&mut self) {
        // SAFETY: The owner is still live on this thread and the clipboard is open.
        if unsafe { CloseClipboard() }.is_err() {
            eprintln!("Glint clipboard close failed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glint_core::image::PixelSize;
    use windows::Win32::{Foundation::E_ACCESSDENIED, System::Memory::GlobalSize};

    fn read(block: &Block, len: usize) -> Vec<u8> {
        // SAFETY: These private blocks have not been transferred to Windows.
        // Check the allocation before borrowing. Copy only while it is locked.
        unsafe {
            assert!(GlobalSize(block.0) >= len);
            let bytes = GlobalLock(block.0).cast::<u8>();
            assert!(!bytes.is_null());
            let result = std::slice::from_raw_parts(bytes, len).to_vec();
            SetLastError(ERROR_SUCCESS);
            let last = GlobalUnlock(block.0).unwrap_err();
            assert!(last.code().is_ok());
            result
        }
    }

    #[test]
    fn prepares_native_png_and_bottom_up_bitmap_without_opening_the_clipboard() {
        let owner = Owner::new().unwrap();
        let size = PixelSize::new(2, 2).unwrap();
        let mut image = PixelFrame::from_pixels(
            size,
            vec![
                21, 31, 41, 255, 51, 61, 71, 255, 81, 91, 101, 255, 111, 121, 131, 255,
            ],
        )
        .unwrap();
        image.refresh_opacity();
        let mut expected = Vec::new();
        glint_media::encode_png(&mut expected, &image).unwrap();
        let (png, dib) = prepare(&image).unwrap();
        assert_eq!(read(&png, expected.len()), expected);
        let bytes = read(&dib, 124 + 16);
        assert_eq!(
            &bytes[..16],
            &[124, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 1, 0, 32, 0]
        );
        assert_eq!(
            &bytes[124..],
            &[
                101, 91, 81, 255, 131, 121, 111, 255, 41, 31, 21, 255, 71, 61, 51, 255
            ]
        );
        drop(owner);
    }

    #[test]
    fn refuses_empty_truncated_oversized_and_transparent_sources() {
        assert!(bitmap(0, 1, &[]).is_err());
        assert!(bitmap(1, 1, &[0; 3]).is_err());
        assert!(bitmap(u32::MAX, u32::MAX, &[0; 4]).is_err());
        let mut transparent = PixelFrame::allocate(PixelSize::new(2, 2).unwrap()).unwrap();
        transparent.refresh_opacity();
        assert!(matches!(prepare(&transparent), Err(e) if e.kind() == io::ErrorKind::InvalidInput));
    }

    #[test]
    #[ignore = "briefly holds the Windows clipboard open without reading or changing it"]
    fn busy_system_clipboard_releases_without_changing_its_contents() {
        use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
        let owner = Owner::new().unwrap();
        let held = Clipboard::open(&owner).unwrap();
        // SAFETY: This metadata query takes no pointers and reads no payload.
        let before = unsafe { GetClipboardSequenceNumber() };
        let attempt = || {
            let other = Owner::new().unwrap();
            Clipboard::open(&other)?.close()
        };
        let result = thread::spawn(attempt).join().unwrap();
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::ResourceBusy);
        // SAFETY: The clipboard remains open on this thread for both queries.
        assert_eq!(unsafe { GetClipboardSequenceNumber() }, before);
        held.close().unwrap();
        thread::spawn(attempt).join().unwrap().unwrap();
    }

    #[test]
    fn retries_short_contention_and_returns_busy_after_a_fixed_budget() {
        for failures in [0, 1, 3, 4, 5] {
            let mut attempts = 0;
            let mut delays = Vec::new();
            let result = open_with_retry(
                || {
                    attempts += 1;
                    if attempts <= failures {
                        Err(windows::core::Error::from_hresult(E_ACCESSDENIED))
                    } else {
                        Ok(())
                    }
                },
                |interval| delays.push(interval.as_millis()),
            );
            assert_eq!(delays, &[10, 20, 40, 80][..failures.min(4)]);
            assert_eq!(attempts, (failures + 1).min(5));
            if failures == 5 {
                assert_eq!(result.unwrap_err().kind(), io::ErrorKind::ResourceBusy);
            } else {
                result.unwrap();
            }
        }
    }
}
