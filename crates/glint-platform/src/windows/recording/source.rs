//! Pull the latest monitor frame at the encoder cadence. Only the selected box
//! crosses into CPU memory, including on displays with a negative origin.

use glint_core::image::{DesktopRect, PixelSize};
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use windows::{
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem,
            GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{POINT, S_OK},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP},
            Direct3D11::*,
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
                IDXGIDevice,
            },
            Gdi::{
                GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromPoint,
            },
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
        },
    },
    core::{Interface, factory},
};

fn monitor_at(bounds: DesktopRect) -> io::Result<HMONITOR> {
    let (x, y) = bounds.origin();
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: The physical point is passed by value. Windows validates the
    // monitor handle and writes only to this initialized MONITORINFO.
    let monitor = unsafe {
        let handle = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL);
        if handle.is_invalid() || !GetMonitorInfoW(handle, &mut info).as_bool() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        handle
    };
    let rect = info.rcMonitor;
    if (rect.left, rect.top) != bounds.origin() || (rect.right, rect.bottom) != bounds.end() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(monitor)
}

fn device() -> io::Result<(ID3D11Device, ID3D11DeviceContext)> {
    let create = |driver| {
        let (mut device, mut context) = (None, None);
        // SAFETY: Use the default adapter and live COM output slots. No custom
        // feature level list, module or caller-owned device memory is provided.
        unsafe {
            D3D11CreateDevice(
                None,
                driver,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        Ok::<_, windows::core::Error>((device, context))
    };
    let (device, context) =
        create(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| create(D3D_DRIVER_TYPE_WARP))?;
    let context = context.ok_or(io::ErrorKind::InvalidData)?;
    let shared = context.cast::<ID3D11Multithread>()?;
    // SAFETY: Enable serialization before exposing the device to the free-threaded pool.
    unsafe {
        let _previous = shared.SetMultithreadProtected(true);
    }
    Ok((device.ok_or(io::ErrorKind::InvalidData)?, context))
}

struct Pool(Direct3D11CaptureFramePool);

impl Drop for Pool {
    fn drop(&mut self) {
        if self.0.Close().is_err() {
            eprintln!("Glint capture pool cleanup failed");
        }
    }
}

pub(super) struct Source {
    item: GraphicsCaptureItem,
    closed: Arc<AtomicBool>,
    closed_token: Option<i64>,
    session: GraphicsCaptureSession,
    pool: Pool,
    context: ID3D11DeviceContext,
    staging: ID3D11Texture2D,
    bounds: DesktopRect,
    monitor: HMONITOR,
    full: SizeInt32,
    region: D3D11_BOX,
    output: PixelSize,
}

impl Drop for Source {
    fn drop(&mut self) {
        if let Some(token) = self.closed_token.take()
            && self.item.RemoveClosed(token).is_err()
        {
            eprintln!("Glint capture event removal failed");
        }
        if self.session.Close().is_err() {
            eprintln!("Glint capture session cleanup failed");
        }
    }
}

impl Source {
    pub(super) fn open(bounds: DesktopRect, area: DesktopRect) -> io::Result<Self> {
        let output = super::recording_size(bounds, area)?;
        if !GraphicsCaptureSession::IsSupported()? {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let monitor = monitor_at(bounds)?;
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // SAFETY: The monitor came from the validated active layout. Windows
        // validates it again and returns an owned capture item for the worker.
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(monitor) }?;
        let full = item.Size()?;
        if full.Width as u32 != bounds.size().width.get()
            || full.Height as u32 != bounds.size().height.get()
        {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let (device, context) = device()?;
        let dxgi = device.cast::<IDXGIDevice>()?;
        // SAFETY: A live D3D11 device backs this DXGI interface.
        let direct: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }?.cast()?;
        let pool = Pool(Direct3D11CaptureFramePool::CreateFreeThreaded(
            &direct,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            full,
        )?);
        let (x, y) = bounds.origin();
        let region = D3D11_BOX {
            left: area.origin().0.abs_diff(x),
            top: area.origin().1.abs_diff(y),
            right: area.end().0.abs_diff(x),
            bottom: area.end().1.abs_diff(y),
            front: 0,
            back: 1,
        };
        let desc = D3D11_TEXTURE2D_DESC {
            Width: region.right - region.left,
            Height: region.bottom - region.top,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut staging = None;
        // SAFETY: The source box fits the selected monitor and the readback
        // texture exactly. CopySubresourceRegion fills it before any CPU read.
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut staging)) }?;
        let staging = staging.ok_or(io::ErrorKind::InvalidData)?;
        let session = pool.0.CreateCaptureSession(&item)?;
        let mut source = Self {
            item,
            closed: Arc::default(),
            closed_token: None,
            session,
            pool,
            context,
            staging,
            bounds,
            monitor,
            full,
            region,
            output,
        };
        // The callback may outlive removal. Never share the context or the
        // session with its thread. A closed item must not repeat stale frames.
        let closed = Arc::clone(&source.closed);
        source.closed_token = Some(source.item.Closed(&TypedEventHandler::new(move |_, _| {
            closed.store(true, Ordering::Release);
            Ok(())
        }))?);
        source.session.StartCapture()?;
        Ok(source)
    }

    pub(super) fn read(&mut self, pixels: &mut [u8]) -> io::Result<bool> {
        if self.closed.load(Ordering::Acquire) || monitor_at(self.bounds)? != self.monitor {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let mut newest: Option<Direct3D11CaptureFrame> = None;
        // Drain at most two slots. A successful null WinRT result is projected
        // as Error::empty() when the pool has no new frame.
        for _ in 0..2 {
            match self.pool.0.TryGetNextFrame() {
                Ok(frame) => {
                    if let Some(previous) = newest.replace(frame) {
                        previous.Close()?;
                    }
                }
                Err(error) if error.code() == S_OK => break,
                Err(error) => return Err(error.into()),
            }
        }
        let Some(frame) = newest else {
            return Ok(false);
        };
        let result = self.copy(&frame, pixels);
        frame.Close()?;
        result.map(|()| true)
    }

    fn copy(&self, frame: &Direct3D11CaptureFrame, pixels: &mut [u8]) -> io::Result<()> {
        if frame.ContentSize()? != self.full {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let access = frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: The live frame owns the DXGI surface. GetInterface requests
        // the exact texture IID and GetDesc writes one local descriptor.
        let texture = unsafe {
            let texture: ID3D11Texture2D = access.GetInterface()?;
            texture.GetDesc(&mut desc);
            texture
        };
        if desc.Width != self.full.Width as u32
            || desc.Height != self.full.Height as u32
            || desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM
            || desc.SampleDesc.Count != 1
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let stride = self.output.width.get() as usize * 4;
        let row_bytes = (self.region.right - self.region.left) as usize * 4;
        let rows = (self.region.bottom - self.region.top) as usize;
        if pixels.len() != stride * self.output.height.get() as usize {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut mapping = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: The validated BGRA source and the staging resource share a
        // device, format and sample count. The box exactly fills subresource 0.
        unsafe {
            self.context.CopySubresourceRegion(
                &self.staging,
                0,
                0,
                0,
                0,
                &texture,
                0,
                Some(&self.region),
            );
            self.context
                .Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapping))?;
        }
        let pitch = mapping.RowPitch as usize;
        let valid = !mapping.pData.is_null()
            && pitch >= row_bytes
            && pitch
                .checked_mul(rows)
                .is_some_and(|len| len <= isize::MAX as usize);
        if valid {
            for row in 0..rows {
                // SAFETY: Each mapped row contains exactly row_bytes initialized
                // bytes followed by unread padding. The separate output is at
                // least as wide and tall. Odd dimensions retain zero-filled edges.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        mapping.pData.cast::<u8>().add(row * pitch),
                        pixels.as_mut_ptr().add(row * stride),
                        row_bytes,
                    );
                }
            }
        }
        // SAFETY: No references into this successful mapping remain.
        unsafe { self.context.Unmap(&self.staging, 0) };
        if !valid {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "reads a live monitor into memory only on an interactive Windows desktop"]
    fn reads_only_the_odd_crop_and_releases_the_session() {
        let _runtime = super::super::Runtime::start().unwrap();
        let screen = crate::active_desktop_monitors().unwrap()[0].bounds();
        let (x, y) = screen.origin();
        let crop = DesktopRect::new(x + 8, y + 8, 319, 179).unwrap();
        for _ in 0..2 {
            let mut source = Source::open(screen, crop).unwrap();
            let mut pixels = vec![0; 320 * 180 * 4];
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while !source.read(&mut pixels).unwrap() {
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            for row in pixels.as_chunks::<1280>().0 {
                assert_eq!(&row[1276..], &[0; 4]);
            }
            assert!(pixels[1280 * 179..].iter().all(|&b| b == 0));
        }
    }
}

#[cfg(test)]
mod exclusion {
    use super::*;
    use std::{
        num::NonZeroIsize,
        time::{Duration, Instant},
    };
    use windows::{
        Win32::{
            Foundation::HWND,
            Graphics::{
                Dwm::DwmFlush,
                Gdi::{GetDC, GetPixel, ReleaseDC, UpdateWindow},
            },
            System::SystemServices::{SS_BLACKRECT, SS_WHITERECT, STATIC_STYLES},
            UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, WINDOW_STYLE, WS_EX_NOACTIVATE, WS_EX_TOPMOST,
                WS_POPUP, WS_VISIBLE,
            },
        },
        core::{PCWSTR, w},
    };

    struct Patch(HWND);

    impl Patch {
        fn color(&self) -> u32 {
            // SAFETY: Read only our own test window. The client DC is
            // released on this thread before returning the system color.
            unsafe {
                let dc = GetDC(Some(self.0));
                assert!(!dc.is_invalid());
                let color = GetPixel(dc, 60, 60);
                assert_eq!(ReleaseDC(Some(self.0), dc), 1);
                assert_ne!(color.0, u32::MAX);
                color.0
            }
        }
        fn show(area: DesktopRect, color: STATIC_STYLES) -> Self {
            let (x, y) = area.origin();
            // SAFETY: STATIC is a system class. Both non-activating windows
            // live on the test thread and contain only synthetic solid colors.
            let window = unsafe {
                CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                    w!("STATIC"),
                    PCWSTR::null(),
                    WS_POPUP | WS_VISIBLE | WINDOW_STYLE(color.0),
                    x,
                    y,
                    area.size().width.get() as i32,
                    area.size().height.get() as i32,
                    None,
                    None,
                    None,
                    None,
                )
            }
            .unwrap();
            let patch = Self(window);
            // SAFETY: This thread owns the patch. Paint and flush only its client area.
            unsafe {
                UpdateWindow(window).ok().unwrap();
                DwmFlush().unwrap();
            }
            patch
        }
    }

    impl Drop for Patch {
        fn drop(&mut self) {
            // SAFETY: The test created this live window on this thread.
            unsafe { DestroyWindow(self.0) }.unwrap();
        }
    }

    #[test]
    #[ignore = "shows two solid test windows and inspects capture in memory"]
    fn capture_omits_excluded_controls_over_a_synthetic_patch() {
        let _runtime = super::super::Runtime::start().unwrap();
        let screen = crate::active_desktop_monitors()
            .unwrap()
            .into_iter()
            .find(|m| m.primary())
            .unwrap()
            .bounds();
        let bounds = DesktopRect::new(96, 96, 240, 200).unwrap();
        let background = Patch::show(bounds, SS_WHITERECT);
        let foreground = Patch::show(bounds, SS_BLACKRECT);
        let crop = DesktopRect::new(140, 140, 128, 96).unwrap();
        let mut source = Source::open(screen, crop).unwrap();
        source.session.SetIsCursorCaptureEnabled(false).unwrap();
        let mut bytes = vec![0; 128 * 96 * 4];
        let (front, back) = (foreground.color(), background.color());
        assert_ne!(front, back);
        let mut wait_for = |color: u32| {
            let [r, g, b, _] = color.to_le_bytes();
            let deadline = Instant::now() + Duration::from_secs(4);
            while Instant::now() < deadline {
                if source.read(&mut bytes).unwrap() {
                    let good = bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .filter(|pixel| {
                            pixel[..3]
                                .iter()
                                .zip([b, g, r])
                                .all(|(&c, expected)| c.abs_diff(expected) < 4)
                        })
                        .count();
                    if good == 128 * 96 {
                        return true;
                    }
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            false
        };
        assert!(wait_for(front), "expected the foreground patch");
        crate::exclude_recording_controls(NonZeroIsize::new(foreground.0.0 as isize).unwrap())
            .unwrap();
        assert!(
            wait_for(back),
            "expected the background patch after exclusion"
        );
    }
}
