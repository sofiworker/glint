//! Reads active Windows display paths and groups paths that share a desktop source.

use crate::{DesktopMonitor, DisplayId, DisplaySource};
use glint_core::image::DesktopRect;
use std::{collections::BTreeMap, io};
use windows::Win32::{
    Devices::Display::{
        DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE, DISPLAYCONFIG_PATH_INFO,
        GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QDC_VIRTUAL_MODE_AWARE,
        QueryDisplayConfig,
    },
    Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_PARAMETER, LPARAM, LUID, RECT},
    Graphics::Gdi::{
        DISPLAYCONFIG_PATH_ACTIVE, DISPLAYCONFIG_PATH_CLONE_GROUP_INVALID,
        DISPLAYCONFIG_PATH_MODE_IDX_INVALID, DISPLAYCONFIG_PATH_SOURCE_MODE_IDX_INVALID,
        DISPLAYCONFIG_PATH_SUPPORT_VIRTUAL_MODE, EnumDisplayMonitors, GetMonitorInfoW, HDC,
        HMONITOR, MONITORINFO,
    },
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::MONITORINFOF_PRIMARY,
    },
};
use windows::core::BOOL;

// Bound driver-reported table sizes and retries while the configuration is changing.
const MAX_PATHS: u32 = 256;
const MAX_MODES: u32 = 1024;
const MAX_MONITORS: usize = 256;
const QUERY_ATTEMPTS: usize = 3;

struct MonitorEnumeration {
    monitors: Vec<DesktopMonitor>,
    failed: bool,
}

/// Enumerates monitors synchronously. `data` comes from the live stack value in
/// `active_desktop_monitors` and is never retained by Windows.
unsafe extern "system" fn monitor_callback(
    monitor: HMONITOR,
    _dc: HDC,
    _clip: *mut RECT,
    data: LPARAM,
) -> BOOL {
    // SAFETY: The caller supplies an aligned pointer to a live MonitorEnumeration and Windows
    // invokes this callback only synchronously for the duration of EnumDisplayMonitors.
    let enumeration = unsafe { &mut *(data.0 as *mut MonitorEnumeration) };
    if enumeration.monitors.len() == MAX_MONITORS {
        enumeration.failed = true;
        return BOOL(0);
    }
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    // SAFETY: `info` is initialized with the required structure size and remains writable for
    // this call. `monitor` is the live handle supplied by EnumDisplayMonitors.
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        enumeration.failed = true;
        return BOOL(0);
    }
    let area = info.rcMonitor;
    let (Some(width), Some(height)) = (
        area.right
            .checked_sub(area.left)
            .and_then(|value| u32::try_from(value).ok()),
        area.bottom
            .checked_sub(area.top)
            .and_then(|value| u32::try_from(value).ok()),
    ) else {
        enumeration.failed = true;
        return BOOL(0);
    };
    let Some(bounds) = DesktopRect::new(area.left, area.top, width, height) else {
        enumeration.failed = true;
        return BOOL(0);
    };
    let mut dpi_x = 96;
    let mut dpi_y = 96;
    // SAFETY: Both pointers refer to initialized, writable integers for this synchronous query.
    // CPUI's locked winit backend uses the same 96-DPI fallback if the API reports an error.
    if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }.is_err() {
        dpi_x = 96;
    }
    let Some(monitor) =
        DesktopMonitor::new(bounds, dpi_x, info.dwFlags & MONITORINFOF_PRIMARY != 0)
    else {
        enumeration.failed = true;
        return BOOL(0);
    };
    enumeration.monitors.push(monitor);
    BOOL(1)
}

/// Returns monitor rectangles and effective DPI in the exact order used by winit 0.30.
pub fn active_desktop_monitors() -> io::Result<Vec<DesktopMonitor>> {
    let mut enumeration = MonitorEnumeration {
        monitors: Vec::with_capacity(MAX_MONITORS),
        failed: false,
    };
    let data = LPARAM(std::ptr::from_mut(&mut enumeration) as isize);
    // SAFETY: The callback uses `data` only synchronously. It copies all output values and does
    // not retain native handles, strings or pointers after this call returns.
    let succeeded = unsafe { EnumDisplayMonitors(None, None, Some(monitor_callback), data) };
    if !succeeded.as_bool() || enumeration.failed {
        return Err(io::Error::other("Windows monitor enumeration failed"));
    }
    Ok(enumeration.monitors)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum GroupKey {
    Source(DisplayId),
    Clone { adapter: (u32, i32), group: u16 },
}

#[derive(Debug, Clone, Copy)]
struct PathRecord {
    key: GroupKey,
    source_id: DisplayId,
    target: DisplayId,
    bounds: Option<DesktopRect>,
}

pub fn active_display_sources() -> io::Result<Vec<DisplaySource>> {
    let (paths, modes, virtual_mode_aware) = query_active_paths()?;
    let mut records = Vec::with_capacity(paths.len());
    for path in &paths {
        if path.flags & DISPLAYCONFIG_PATH_ACTIVE == 0 {
            continue;
        }
        records.push(path_record(path, &modes, virtual_mode_aware)?);
    }
    group_sources(records)
}

fn query_active_paths() -> io::Result<(
    Vec<DISPLAYCONFIG_PATH_INFO>,
    Vec<DISPLAYCONFIG_MODE_INFO>,
    bool,
)> {
    let flags = QDC_ONLY_ACTIVE_PATHS | QDC_VIRTUAL_MODE_AWARE;
    match query_paths(flags, true) {
        Err(error) if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER.0 as i32) => {
            query_paths(QDC_ONLY_ACTIVE_PATHS, false)
        }
        result => result,
    }
}

fn query_paths(
    flags: windows::Win32::Devices::Display::QUERY_DISPLAY_CONFIG_FLAGS,
    virtual_mode_aware: bool,
) -> io::Result<(
    Vec<DISPLAYCONFIG_PATH_INFO>,
    Vec<DISPLAYCONFIG_MODE_INFO>,
    bool,
)> {
    for _ in 0..QUERY_ATTEMPTS {
        let (mut path_count, mut mode_count) = (0, 0);
        // SAFETY: both output pointers refer to live, writable integers for this call.
        let status =
            unsafe { GetDisplayConfigBufferSizes(flags, &mut path_count, &mut mode_count) };
        if status.0 != 0 {
            return Err(win32_error(status.0));
        }
        if path_count > MAX_PATHS || mode_count > MAX_MODES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Windows reported an excessive display topology size",
            ));
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        // SAFETY: each pointer addresses an initialized array with the capacity returned above.
        let status = unsafe {
            QueryDisplayConfig(
                flags,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        if status == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if status.0 != 0 {
            return Err(win32_error(status.0));
        }
        if path_count as usize > paths.len() || mode_count as usize > modes.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Windows returned display counts beyond the provided buffers",
            ));
        }
        paths.truncate(path_count as usize);
        modes.truncate(mode_count as usize);
        return Ok((paths, modes, virtual_mode_aware));
    }
    Err(io::Error::from(io::ErrorKind::Interrupted))
}

fn path_record(
    path: &DISPLAYCONFIG_PATH_INFO,
    modes: &[DISPLAYCONFIG_MODE_INFO],
    virtual_mode_aware: bool,
) -> io::Result<PathRecord> {
    let adapter = adapter_id(path.sourceInfo.adapterId);
    let source_id = DisplayId {
        adapter,
        id: path.sourceInfo.id,
    };
    let target = DisplayId {
        adapter: adapter_id(path.targetInfo.adapterId),
        id: path.targetInfo.id,
    };
    // SAFETY: the source info union contains either `modeInfoIdx` or the virtual-mode bitfields,
    // as selected by the path's `DISPLAYCONFIG_PATH_SUPPORT_VIRTUAL_MODE` flag.
    let (mode_index, clone_group) = unsafe {
        if virtual_mode_aware && path.flags & DISPLAYCONFIG_PATH_SUPPORT_VIRTUAL_MODE != 0 {
            let bits = path.sourceInfo.Anonymous.Anonymous._bitfield;
            let source_mode_index = (bits >> 16) as u16;
            let clone_group = bits as u16;
            (
                (u32::from(source_mode_index) != DISPLAYCONFIG_PATH_SOURCE_MODE_IDX_INVALID)
                    .then_some(u32::from(source_mode_index)),
                (clone_group != DISPLAYCONFIG_PATH_CLONE_GROUP_INVALID as u16)
                    .then_some(clone_group),
            )
        } else {
            let mode_index = path.sourceInfo.Anonymous.modeInfoIdx;
            (
                (mode_index != DISPLAYCONFIG_PATH_MODE_IDX_INVALID).then_some(mode_index),
                None,
            )
        }
    };
    let bounds = mode_index
        .map(|index| source_bounds(index, source_id, modes))
        .transpose()?;
    let key = match (mode_index, clone_group) {
        (None, Some(group)) => GroupKey::Clone { adapter, group },
        _ => GroupKey::Source(source_id),
    };
    Ok(PathRecord {
        key,
        source_id,
        target,
        bounds,
    })
}

fn source_bounds(
    index: u32,
    source_id: DisplayId,
    modes: &[DISPLAYCONFIG_MODE_INFO],
) -> io::Result<DesktopRect> {
    let mode = modes.get(index as usize).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "display source mode index is out of range",
        )
    })?;
    if mode.infoType != DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE
        || adapter_id(mode.adapterId) != source_id.adapter
        || mode.id != source_id.id
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "display source mode does not match its active path",
        ));
    }
    // SAFETY: `infoType` is SOURCE, so `sourceMode` is the active member of the mode union.
    let source = unsafe { mode.Anonymous.sourceMode };
    DesktopRect::new(
        source.position.x,
        source.position.y,
        source.width,
        source.height,
    )
    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid display source bounds"))
}

fn group_sources(records: impl IntoIterator<Item = PathRecord>) -> io::Result<Vec<DisplaySource>> {
    let mut sources = BTreeMap::new();
    for record in records {
        let source = sources.entry(record.key).or_insert_with(|| DisplaySource {
            sources: Vec::new(),
            bounds: record.bounds,
            targets: Vec::new(),
        });
        if source.bounds.is_some() && record.bounds.is_some() && source.bounds != record.bounds {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "paths for one desktop source have different bounds",
            ));
        }
        source.bounds = source.bounds.or(record.bounds);
        source.sources.push(record.source_id);
        source.targets.push(record.target);
    }
    for source in sources.values_mut() {
        source.sources.sort_unstable();
        source.sources.dedup();
        source.targets.sort_unstable();
        source.targets.dedup();
    }
    Ok(sources.into_values().collect())
}

fn adapter_id(value: LUID) -> (u32, i32) {
    (value.LowPart, value.HighPart)
}

fn win32_error(code: u32) -> io::Error {
    io::Error::from_raw_os_error(code as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Devices::Display::{
        DISPLAYCONFIG_MODE_INFO_0, DISPLAYCONFIG_PATH_SOURCE_INFO,
        DISPLAYCONFIG_PATH_SOURCE_INFO_0, DISPLAYCONFIG_PATH_SOURCE_INFO_0_0,
        DISPLAYCONFIG_PATH_TARGET_INFO, DISPLAYCONFIG_SOURCE_MODE,
    };

    fn record(source: u32, target: u32, x: i32, width: u32) -> PathRecord {
        let adapter = (7, 0);
        let source_id = DisplayId {
            adapter,
            id: source,
        };
        PathRecord {
            key: GroupKey::Source(source_id),
            source_id,
            target: DisplayId {
                adapter,
                id: target,
            },
            bounds: DesktopRect::new(x, 0, width, 1080),
        }
    }

    #[test]
    fn mirrored_paths_share_one_source_and_keep_both_targets() {
        let sources =
            group_sources([record(0, 0, -1920, 1920), record(0, 1, -1920, 1920)]).unwrap();
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].targets.len(), 2);
        assert_eq!(sources[0].desktop_bounds().unwrap().origin().0, -1920);
    }

    #[test]
    fn extended_paths_keep_separate_source_rectangles() {
        let sources = group_sources([record(0, 0, 0, 1920), record(1, 1, 1920, 2560)]).unwrap();
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].desktop_bounds().unwrap().origin().0, 0);
        assert_eq!(sources[1].desktop_bounds().unwrap().origin().0, 1920);
    }

    #[test]
    fn clone_group_fallback_combines_paths_without_source_modes() {
        let adapter = (7, 0);
        let mut first = record(0, 0, 0, 0);
        first.key = GroupKey::Clone { adapter, group: 12 };
        first.bounds = None;
        let mut second = record(1, 1, 0, 0);
        second.key = first.key;
        second.bounds = None;
        let sources = group_sources([first, second]).unwrap();
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].sources.len(), 2);
        assert_eq!(sources[0].targets.len(), 2);
        assert_eq!(sources[0].desktop_bounds(), None);
    }

    #[test]
    fn rejects_inconsistent_source_rectangles() {
        let error = group_sources([record(0, 0, 0, 1920), record(0, 1, 0, 2560)]).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn reads_virtual_source_and_clone_group_bitfields() {
        let adapter = LUID {
            LowPart: 4,
            HighPart: 0,
        };
        let source = DISPLAYCONFIG_SOURCE_MODE {
            width: 1920,
            height: 1080,
            position: windows::Win32::Foundation::POINTL { x: -1920, y: 0 },
            ..DISPLAYCONFIG_SOURCE_MODE::default()
        };
        let mode = DISPLAYCONFIG_MODE_INFO {
            infoType: DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE,
            id: 0,
            adapterId: adapter,
            Anonymous: DISPLAYCONFIG_MODE_INFO_0 { sourceMode: source },
        };
        let path = virtual_path(
            0,
            0,
            0,
            DISPLAYCONFIG_PATH_CLONE_GROUP_INVALID as u16,
            adapter,
        );
        let source_path = path_record(&path, &[mode], true).unwrap();
        assert_eq!(source_path.key, GroupKey::Source(source_path.source_id));
        assert_eq!(source_path.bounds.unwrap().origin().0, -1920);

        let path = virtual_path(
            1,
            1,
            DISPLAYCONFIG_PATH_SOURCE_MODE_IDX_INVALID as u16,
            12,
            adapter,
        );
        let clone_path = path_record(&path, &[], true).unwrap();
        assert_eq!(
            clone_path.key,
            GroupKey::Clone {
                adapter: (4, 0),
                group: 12
            }
        );
        assert_eq!(clone_path.bounds, None);
    }

    fn virtual_path(
        source_id: u32,
        target_id: u32,
        source_mode_index: u16,
        clone_group_id: u16,
        adapter: LUID,
    ) -> DISPLAYCONFIG_PATH_INFO {
        let source_bits = u32::from(clone_group_id) | (u32::from(source_mode_index) << 16);
        DISPLAYCONFIG_PATH_INFO {
            sourceInfo: DISPLAYCONFIG_PATH_SOURCE_INFO {
                adapterId: adapter,
                id: source_id,
                Anonymous: DISPLAYCONFIG_PATH_SOURCE_INFO_0 {
                    Anonymous: DISPLAYCONFIG_PATH_SOURCE_INFO_0_0 {
                        _bitfield: source_bits,
                    },
                },
                statusFlags: 0,
            },
            targetInfo: DISPLAYCONFIG_PATH_TARGET_INFO {
                adapterId: adapter,
                id: target_id,
                ..DISPLAYCONFIG_PATH_TARGET_INFO::default()
            },
            flags: DISPLAYCONFIG_PATH_ACTIVE | DISPLAYCONFIG_PATH_SUPPORT_VIRTUAL_MODE,
        }
    }
}
