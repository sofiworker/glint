//! One geometry-only snapshot for selection on an already captured desktop.

use glint_core::image::DesktopRect;
use std::{io, mem::size_of, ptr};
use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
    UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GetShellWindow, GetWindowLongW, GetWindowRect, IsIconic,
        IsWindowVisible, WS_EX_TRANSPARENT,
    },
};
use windows::core::BOOL;

// Limit both the native snapshot and the per-pointer hit test. Prefer the topmost windows.
const MAX_WINDOWS: usize = 512;

struct Snapshot {
    shell: HWND,
    rectangles: Vec<DesktopRect>,
}

/// Returns up to 512 visible top-level frames in Windows enumeration order, front first.
///
/// Reads only geometry and visibility. Does not retain handles or request window content.
/// Windows that disappear or cannot be measured during the snapshot are skipped.
///
/// # Errors
/// Returns an error when Windows cannot enumerate the desktop. Manual selection does not
/// depend on this snapshot.
pub fn visible_window_bounds() -> io::Result<Vec<DesktopRect>> {
    let mut snapshot = Snapshot {
        // SAFETY: The shell handle is borrowed only for equality comparisons during enumeration.
        shell: unsafe { GetShellWindow() },
        rectangles: Vec::with_capacity(MAX_WINDOWS),
    };
    let data = LPARAM(ptr::from_mut(&mut snapshot) as isize);
    // SAFETY: EnumWindows calls collect synchronously and does not retain the pointer.
    // No other reference accesses the stack value while a callback is running.
    let result = unsafe { EnumWindows(Some(collect), data) };
    if snapshot.rectangles.len() < MAX_WINDOWS {
        result.map_err(io::Error::other)?;
    }
    Ok(snapshot.rectangles)
}

unsafe extern "system" fn collect(window: HWND, data: LPARAM) -> BOOL {
    // SAFETY: The only caller passes an aligned, exclusive pointer for the synchronous enumeration.
    let snapshot = unsafe { &mut *(data.0 as *mut Snapshot) };
    if window != snapshot.shell
        && let Some(bounds) = bounds(window)
    {
        // Capacity was reserved before entering Windows. Returning false stops at the bound.
        snapshot.rectangles.push(bounds);
    }
    BOOL::from(snapshot.rectangles.len() < MAX_WINDOWS)
}

fn bounds(window: HWND) -> Option<DesktopRect> {
    // SAFETY: All three read-only queries accept the HWND borrowed from EnumWindows.
    // An invalidated handle cannot be dereferenced by Rust.
    let visible = unsafe {
        IsWindowVisible(window).as_bool()
            && !IsIconic(window).as_bool()
            && GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 == 0
    };
    if !visible {
        return None;
    }
    let mut cloaked = 0_u32;
    // SAFETY: DWMWA_CLOAKED writes a DWORD. The pointer is valid until the call returns.
    let status = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            ptr::from_mut(&mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
    };
    if status.is_ok() && cloaked != 0 {
        return None;
    }
    let mut rect = RECT::default();
    // SAFETY: DWMWA_EXTENDED_FRAME_BOUNDS writes a RECT into the supplied initialized storage.
    // The fallback takes the same writable rectangle when the compositor has no frame bounds.
    unsafe {
        if DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            ptr::from_mut(&mut rect).cast(),
            size_of::<RECT>() as u32,
        )
        .is_err()
        {
            GetWindowRect(window, &mut rect).ok()?;
        }
    }
    rectangle(rect)
}

fn rectangle(rect: RECT) -> Option<DesktopRect> {
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return None;
    }
    DesktopRect::between((rect.left, rect.top), (rect.right, rect.bottom))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_signed_window_origins_and_skips_inverted_or_empty_rectangles() {
        let frame = RECT {
            left: -600,
            top: -120,
            right: 40,
            bottom: 360,
        };
        assert_eq!(rectangle(frame), DesktopRect::new(-600, -120, 640, 480));
        assert!(
            rectangle(RECT {
                right: -601,
                ..frame
            })
            .is_none()
        );
        assert!(
            rectangle(RECT {
                bottom: -120,
                ..frame
            })
            .is_none()
        );
    }
}
