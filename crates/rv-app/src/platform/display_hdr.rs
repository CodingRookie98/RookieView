// SPDX-License-Identifier: GPL-3.0-only
//! Active-monitor HDR capability discovery via Windows DisplayConfig with safe SDR fallback.
//!
//! Windows queries `MonitorFromWindow` -> `GetMonitorInfoW` -> `QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS)`
//! -> `DisplayConfigGetDeviceInfo` (`GET_SOURCE_NAME` / `GET_TARGET_NAME` / `GET_ADVANCED_COLOR_INFO`
//! / `GET_SDR_WHITE_LEVEL`) using the already-locked `windows-sys` `Win32_Devices_Display` feature.
//! Non-Windows platforms return [`HdrDisplayCapabilities::default`] without linking extra libraries.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use rv_core::{ActiveHdrPipeline, HdrDisplayCapabilities};

/// Default TTL between OS DisplayConfig queries to avoid per-frame kernel calls.
pub const DEFAULT_DISPLAY_HDR_TTL: Duration = Duration::from_secs(2);

/// Bit positions inside `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO`.
const ADV_COLOR_SUPPORTED_BIT: u32 = 1 << 0;
const ADV_COLOR_ENABLED_BIT: u32 = 1 << 1;
const ADV_COLOR_FORCE_DISABLED_BIT: u32 = 1 << 3;

/// Convert the raw `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO` bitfield into `(supported, enabled)`.
#[must_use]
pub const fn decode_advanced_color_bits(value: u32) -> (bool, bool) {
    let force_disabled = (value & ADV_COLOR_FORCE_DISABLED_BIT) != 0;
    let supported = (value & ADV_COLOR_SUPPORTED_BIT) != 0 && !force_disabled;
    let enabled = supported && (value & ADV_COLOR_ENABLED_BIT) != 0;
    (supported, enabled)
}

/// Convert `DISPLAYCONFIG_SDR_WHITE_LEVEL.SDRWhiteLevel` (1/1000ths of 80 nits) into cd/m².
#[must_use]
pub fn sdr_white_level_to_nits(raw: u32) -> Option<f32> {
    if raw == 0 {
        return None;
    }
    let nits = (raw as f32) * 80.0 / 1000.0;
    (nits.is_finite() && nits > 0.0).then_some(nits)
}

/// Merge swapchain-level peak luminance and active pipeline reported by a native HDR presenter
/// into a [`HdrDisplayCapabilities`] snapshot discovered from the OS.
#[must_use]
pub fn merge_surface_hdr_info(
    mut caps: HdrDisplayCapabilities,
    surface_max_nits: Option<f32>,
    active_pipeline: ActiveHdrPipeline,
) -> HdrDisplayCapabilities {
    if let Some(nits) = surface_max_nits
        && nits.is_finite()
        && nits > 0.0
    {
        caps.detected_peak_nits = Some(nits.round().clamp(1.0, 10_000.0) as u32);
    }
    caps.active_pipeline = active_pipeline;
    caps
}

/// Probe HDR capabilities for the monitor containing `hwnd` (null falls back to the primary monitor).
#[must_use]
#[cfg(windows)]
pub fn probe_display_hdr_for_hwnd(hwnd: *mut core::ffi::c_void) -> HdrDisplayCapabilities {
    probe_windows_display_hdr(hwnd)
}

/// Probe HDR capabilities on non-Windows platforms (safe SDR fallback).
#[must_use]
#[cfg(not(windows))]
pub fn probe_display_hdr_for_hwnd(_hwnd: *mut core::ffi::c_void) -> HdrDisplayCapabilities {
    HdrDisplayCapabilities::default()
}

/// Probe HDR capabilities for the foreground window's monitor (or primary monitor).
#[must_use]
#[cfg(windows)]
pub fn probe_active_display_hdr() -> HdrDisplayCapabilities {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    // SAFETY: `GetForegroundWindow` takes no pointers and returns a valid HWND or null.
    let hwnd = unsafe { GetForegroundWindow() };
    probe_windows_display_hdr(hwnd)
}

/// Probe HDR capabilities on non-Windows platforms (safe SDR fallback).
#[must_use]
#[cfg(not(windows))]
pub fn probe_active_display_hdr() -> HdrDisplayCapabilities {
    HdrDisplayCapabilities::default()
}

#[cfg(windows)]
fn wide_buf_to_string(buf: &[u16]) -> Option<String> {
    let end = buf.iter().position(|&unit| unit == 0).unwrap_or(buf.len());
    if end == 0 {
        return None;
    }
    let text = String::from_utf16_lossy(&buf[..end]).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

#[cfg(windows)]
fn probe_windows_display_hdr(hwnd: *mut core::ffi::c_void) -> HdrDisplayCapabilities {
    use windows_sys::Win32::Devices::Display::{
        DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
        DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
        DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO,
        DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SDR_WHITE_LEVEL,
        DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS,
        QueryDisplayConfig,
    };
    use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFOEXW,
        MonitorFromWindow,
    };

    let mut caps = HdrDisplayCapabilities::default();
    // SAFETY: All Win32 structs are zero-initialized with matching `cbSize`/`header.size` and live
    // on the stack for the duration of each synchronous call; no pointers escape this function.
    unsafe {
        let flags = if hwnd.is_null() {
            MONITOR_DEFAULTTOPRIMARY
        } else {
            MONITOR_DEFAULTTONEAREST
        };
        let monitor = MonitorFromWindow(hwnd, flags);
        if monitor.is_null() {
            return caps;
        }
        let mut monitor_info = MONITORINFOEXW::default();
        monitor_info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, &mut monitor_info.monitorInfo) == 0 {
            return caps;
        }
        let target_gdi_name = wide_buf_to_string(&monitor_info.szDevice);
        let Some(target_gdi_name) = target_gdi_name else {
            return caps;
        };

        let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> = Vec::new();
        let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> = Vec::new();
        let mut loaded = false;
        for _ in 0..3 {
            let mut path_count: u32 = 0;
            let mut mode_count: u32 = 0;
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
                != ERROR_SUCCESS
            {
                return caps;
            }
            if path_count == 0 {
                return caps;
            }
            paths.resize(path_count as usize, DISPLAYCONFIG_PATH_INFO::default());
            modes.resize(mode_count as usize, DISPLAYCONFIG_MODE_INFO::default());
            let err = QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                std::ptr::null_mut(),
            );
            if err == ERROR_SUCCESS {
                paths.truncate(path_count as usize);
                loaded = true;
                break;
            }
            if err != ERROR_INSUFFICIENT_BUFFER {
                return caps;
            }
        }
        if !loaded {
            return caps;
        }

        for path in &paths {
            let mut source_name = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            source_name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source_name.header.size =
                std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            source_name.header.adapterId = path.sourceInfo.adapterId;
            source_name.header.id = path.sourceInfo.id;
            if DisplayConfigGetDeviceInfo(&mut source_name.header) != ERROR_SUCCESS as i32 {
                continue;
            }
            let Some(gdi_name) = wide_buf_to_string(&source_name.viewGdiDeviceName) else {
                continue;
            };
            if !gdi_name.eq_ignore_ascii_case(&target_gdi_name) {
                continue;
            }

            let mut target_name = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            target_name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            target_name.header.size =
                std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
            target_name.header.adapterId = path.targetInfo.adapterId;
            target_name.header.id = path.targetInfo.id;
            if DisplayConfigGetDeviceInfo(&mut target_name.header) == ERROR_SUCCESS as i32 {
                caps.display_name = wide_buf_to_string(&target_name.monitorFriendlyDeviceName);
            }

            let mut adv = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
            adv.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
            adv.header.size = std::mem::size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32;
            adv.header.adapterId = path.targetInfo.adapterId;
            adv.header.id = path.targetInfo.id;
            if DisplayConfigGetDeviceInfo(&mut adv.header) == ERROR_SUCCESS as i32 {
                let (supported, enabled) = decode_advanced_color_bits(adv.Anonymous.value);
                caps.hdr_supported = supported;
                caps.hdr_enabled = enabled;
            }

            let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL {
                header: std::mem::zeroed(),
                SDRWhiteLevel: 0,
            };
            white.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL;
            white.header.size = std::mem::size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32;
            white.header.adapterId = path.targetInfo.adapterId;
            white.header.id = path.targetInfo.id;
            if DisplayConfigGetDeviceInfo(&mut white.header) == ERROR_SUCCESS as i32 {
                caps.detected_sdr_white_nits = sdr_white_level_to_nits(white.SDRWhiteLevel);
            }
            break;
        }
    }
    caps
}

#[derive(Debug, Default)]
struct DisplayHdrCacheState {
    monitor_key: Option<isize>,
    last_query: Option<Instant>,
    caps: Option<HdrDisplayCapabilities>,
}

/// TTL-cached monitor HDR capability probe safe for frequent UI/render queries.
pub struct DisplayHdrCache {
    inner: Mutex<DisplayHdrCacheState>,
    ttl: Duration,
    probe: Box<dyn Fn(isize) -> HdrDisplayCapabilities + Send + Sync>,
}

impl Default for DisplayHdrCache {
    fn default() -> Self {
        Self::new(DEFAULT_DISPLAY_HDR_TTL)
    }
}

impl DisplayHdrCache {
    /// Construct a cache backed by the OS DisplayConfig probe with the given refresh TTL.
    #[must_use]
    pub fn new(ttl: Duration) -> Self {
        Self {
            inner: Mutex::new(DisplayHdrCacheState::default()),
            ttl,
            probe: Box::new(|raw_hwnd| {
                probe_display_hdr_for_hwnd(raw_hwnd as *mut core::ffi::c_void)
            }),
        }
    }

    /// Construct a cache backed by a custom probe closure (used by deterministic tests).
    #[must_use]
    pub fn with_probe(
        ttl: Duration,
        probe: impl Fn(isize) -> HdrDisplayCapabilities + Send + Sync + 'static,
    ) -> Self {
        Self {
            inner: Mutex::new(DisplayHdrCacheState::default()),
            ttl,
            probe: Box::new(probe),
        }
    }

    /// Return cached HDR capabilities for `hwnd`, refreshing only when the handle changes or TTL expires.
    #[must_use]
    pub fn for_hwnd(&self, hwnd: *mut core::ffi::c_void) -> HdrDisplayCapabilities {
        let key = hwnd as isize;
        let now = Instant::now();
        {
            let guard = match self.inner.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            if guard.monitor_key == Some(key)
                && let Some(last) = guard.last_query
                && now.duration_since(last) < self.ttl
                && let Some(caps) = guard.caps.as_ref()
            {
                return caps.clone();
            }
        }
        let fresh = (self.probe)(key);
        let mut guard = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.monitor_key = Some(key);
        guard.last_query = Some(now);
        guard.caps = Some(fresh.clone());
        fresh
    }

    /// Force the next lookup to re-query the OS (e.g. after `WM_DISPLAYCHANGE`).
    pub fn invalidate(&self) {
        let mut guard = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.last_query = None;
    }
}
