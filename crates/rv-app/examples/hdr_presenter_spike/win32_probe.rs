// SPDX-License-Identifier: GPL-3.0-only
//! Win32 overlay/underlay HWND management, subclass listener, and DisplayConfig HDR probe.

use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Once};

use windows_sys::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
    DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SDR_WHITE_LEVEL, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DisplayConfigGetDeviceInfo,
    GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW,
    MonitorFromWindow,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, HTTRANSPARENT, RegisterClassW, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetWindowPos, WM_DISPLAYCHANGE,
    WM_DPICHANGED, WM_NCDESTROY, WM_NCHITTEST, WM_WINDOWPOSCHANGED, WNDCLASSW, WS_CHILD,
    WS_CLIPSIBLINGS, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
};

use super::hdr_backend::PresenterRoute;

const OVERLAY_CLASS_NAME: &[u16] = &[
    b'R' as u16,
    b'o' as u16,
    b'o' as u16,
    b'k' as u16,
    b'i' as u16,
    b'e' as u16,
    b'V' as u16,
    b'i' as u16,
    b'e' as u16,
    b'w' as u16,
    b':' as u16,
    b':' as u16,
    b'H' as u16,
    b'd' as u16,
    b'r' as u16,
    b'S' as u16,
    b'p' as u16,
    b'i' as u16,
    b'k' as u16,
    b'e' as u16,
    0,
];
pub const SUBCLASS_ID: usize = 0x5256_4844_5231;

/// Combined live display HDR telemetry from `DisplayConfig` and `wgpu::Surface::display_hdr_info`.
#[derive(Debug, Clone, Default)]
pub struct DisplayHdrProbe {
    pub hmonitor: isize,
    pub device_name: String,
    pub hdr_supported: bool,
    pub hdr_enabled: bool,
    pub wide_color_enforced: bool,
    pub force_disabled: bool,
    pub bits_per_color_dc: u32,
    pub sdr_white_nits_dc: Option<f32>,
    pub wgpu_hdr: Option<bool>,
    pub wgpu_max_nits: Option<f32>,
    pub wgpu_max_full_nits: Option<f32>,
    pub wgpu_min_nits: Option<f32>,
    pub wgpu_sdr_white_nits: Option<f32>,
    pub wgpu_bits_per_color: Option<u8>,
}

impl DisplayHdrProbe {
    pub fn is_hdr_active(&self) -> bool {
        self.hdr_enabled || self.wgpu_hdr == Some(true)
    }

    pub fn effective_sdr_white_nits(&self) -> f32 {
        let candidate = self
            .wgpu_sdr_white_nits
            .or(self.sdr_white_nits_dc)
            .unwrap_or(80.0);
        if candidate.is_finite() && candidate > 1.0 {
            candidate
        } else {
            80.0
        }
    }
}

/// Shared subclass notification state updated by the Win32 subclass proc.
pub struct SubclassShared {
    pub overlay_hwnd: AtomicIsize,
    pub route: AtomicU8,
    pub overlay_visible: AtomicBool,
    event_seq: AtomicU64,
    last_event: Mutex<&'static str>,
}

impl SubclassShared {
    pub fn new(route: PresenterRoute) -> Self {
        Self {
            overlay_hwnd: AtomicIsize::new(0),
            route: AtomicU8::new(route.as_u8()),
            overlay_visible: AtomicBool::new(false),
            event_seq: AtomicU64::new(0),
            last_event: Mutex::new("init"),
        }
    }

    fn record_event(&self, label: &'static str) {
        self.event_seq.fetch_add(1, Ordering::Release);
        if let Ok(mut guard) = self.last_event.lock() {
            *guard = label;
        }
    }

    pub fn event_seq(&self) -> u64 {
        self.event_seq.load(Ordering::Acquire)
    }

    pub fn last_event_label(&self) -> &'static str {
        self.last_event
            .lock()
            .map(|guard| *guard)
            .unwrap_or("unknown")
    }
}

pub fn register_overlay_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: Class name is NUL-terminated static UTF-16; module handle is the current exe.
        unsafe {
            let hinst = GetModuleHandleW(ptr::null());
            let wc = WNDCLASSW {
                lpfnWndProc: Some(overlay_wnd_proc),
                hInstance: hinst,
                lpszClassName: OVERLAY_CLASS_NAME.as_ptr(),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
        }
    });
}

pub fn create_overlay_hwnd(main_hwnd: HWND, route: PresenterRoute) -> Result<HWND, String> {
    let (ex_style, style, parent) = match route {
        PresenterRoute::Underlay => (
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            WS_POPUP,
            ptr::null_mut(),
        ),
        PresenterRoute::Child => (
            WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            WS_CHILD | WS_CLIPSIBLINGS,
            main_hwnd,
        ),
    };
    // SAFETY: `OVERLAY_CLASS_NAME` was registered; `parent` is null (unowned popup) or `main_hwnd`.
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            OVERLAY_CLASS_NAME.as_ptr(),
            ptr::null(),
            style,
            0,
            0,
            1,
            1,
            parent,
            ptr::null_mut(),
            GetModuleHandleW(ptr::null()),
            ptr::null(),
        )
    };
    if hwnd.is_null() {
        return Err(format!(
            "CreateWindowExW failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(hwnd)
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCHITTEST {
        // Let mouse/wheel/right-click hit-tests pass through to GPUI.
        return HTTRANSPARENT as LRESULT;
    }
    // SAFETY: Standard fallback window procedure for the overlay class.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

pub fn install_subclass(main_hwnd: HWND, shared: &Arc<SubclassShared>) -> bool {
    let raw = Arc::into_raw(Arc::clone(shared)) as usize;
    // SAFETY: `main_hwnd` is the live UI-thread window; `raw` is released in `WM_NCDESTROY`
    // (or immediately below if installation fails).
    let ok = unsafe { SetWindowSubclass(main_hwnd, Some(main_subclass_proc), SUBCLASS_ID, raw) };
    if ok == 0 {
        // SAFETY: `SetWindowSubclass` failed so the callback will never own `raw`.
        unsafe {
            let _ = Arc::from_raw(raw as *const SubclassShared);
        }
        false
    } else {
        true
    }
}

pub fn remove_subclass(main_hwnd: HWND) {
    // SAFETY: Removing the subclass before returning prevents dangling callbacks if
    // `SpikeHdrBackend` drops ahead of `main_hwnd`.
    unsafe {
        let _ = RemoveWindowSubclass(main_hwnd, Some(main_subclass_proc), SUBCLASS_ID);
    }
}

unsafe extern "system" fn main_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    uid_subclass: usize,
    ref_data: usize,
) -> LRESULT {
    if ref_data != 0 {
        // SAFETY: `ref_data` was produced by `Arc::into_raw` in `install_subclass` and stays
        // alive until `WM_NCDESTROY` removes the subclass and drops that `Arc`.
        let shared = unsafe { &*(ref_data as *const SubclassShared) };
        match msg {
            WM_DISPLAYCHANGE => shared.record_event("WM_DISPLAYCHANGE"),
            WM_DPICHANGED => shared.record_event("WM_DPICHANGED"),
            WM_WINDOWPOSCHANGED => {
                shared.record_event("WM_WINDOWPOSCHANGED");
                let overlay = shared.overlay_hwnd.load(Ordering::Acquire) as HWND;
                let route = PresenterRoute::from_u8(shared.route.load(Ordering::Acquire));
                let visible = shared.overlay_visible.load(Ordering::Acquire);
                if !overlay.is_null() && visible {
                    let _ = sync_overlay_geometry(hwnd, overlay, route, false);
                }
            }
            WM_NCDESTROY => {
                // SAFETY: Reclaim the `Arc` passed to `SetWindowSubclass` and detach cleanly.
                let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
                unsafe {
                    let _ = RemoveWindowSubclass(hwnd, Some(main_subclass_proc), uid_subclass);
                    let _ = Arc::from_raw(ref_data as *const SubclassShared);
                }
                return result;
            }
            _ => {}
        }
    }
    // SAFETY: Forward unhandled messages down the subclass chain.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

pub fn sync_overlay_geometry(
    main_hwnd: HWND,
    overlay_hwnd: HWND,
    route: PresenterRoute,
    ensure_shown: bool,
) -> Option<(i32, i32, i32, i32)> {
    if overlay_hwnd.is_null() {
        return None;
    }
    let mut rc = RECT::default();
    // SAFETY: `rc` is valid stack storage for `GetClientRect`.
    if unsafe { GetClientRect(main_hwnd, &mut rc) } == 0 {
        return None;
    }
    let width = rc.right - rc.left;
    let height = rc.bottom - rc.top;
    if width <= 0 || height <= 0 {
        return None;
    }
    let (x, y, insert_after, mut flags) = match route {
        PresenterRoute::Underlay => {
            let mut origin = POINT { x: 0, y: 0 };
            // SAFETY: `origin` is valid stack storage for `ClientToScreen`.
            if unsafe { ClientToScreen(main_hwnd, &mut origin) } == 0 {
                return None;
            }
            // Place the unowned popup strictly immediately behind `main_hwnd`.
            (origin.x, origin.y, main_hwnd, SWP_NOACTIVATE)
        }
        PresenterRoute::Child => (0, 0, ptr::null_mut(), SWP_NOACTIVATE | SWP_NOZORDER),
    };
    if ensure_shown {
        flags |= SWP_SHOWWINDOW;
    } else if route == PresenterRoute::Child {
        flags |= SWP_NOMOVE | SWP_NOSIZE;
    }
    // SAFETY: Both HWNDs are valid; `SWP_NOACTIVATE` prevents focus stealing.
    let _ = unsafe { SetWindowPos(overlay_hwnd, insert_after, x, y, width, height, flags) };
    Some((x, y, width, height))
}

pub fn query_display_config_hdr(hwnd: HWND) -> DisplayHdrProbe {
    let mut probe = DisplayHdrProbe::default();
    // SAFETY: `MonitorFromWindow` accepts any HWND and returns null on failure.
    let hmonitor: HMONITOR = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    if hmonitor.is_null() {
        return probe;
    }
    probe.hmonitor = hmonitor as isize;

    let mut mon_info = MONITORINFOEXW::default();
    mon_info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: `mon_info` is properly sized with `cbSize`.
    if unsafe { GetMonitorInfoW(hmonitor, &mut mon_info.monitorInfo) } == 0 {
        return probe;
    }
    let end = mon_info
        .szDevice
        .iter()
        .position(|&u| u == 0)
        .unwrap_or(mon_info.szDevice.len());
    probe.device_name = String::from_utf16_lossy(&mon_info.szDevice[..end]);

    let mut path_count = 0u32;
    let mut mode_count = 0u32;
    // SAFETY: Out pointers are live stack `u32`s.
    if unsafe {
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
    } != ERROR_SUCCESS
    {
        return probe;
    }
    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
    // SAFETY: Vectors are sized to the counts returned above.
    if unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            ptr::null_mut(),
        )
    } != ERROR_SUCCESS
    {
        return probe;
    }

    for path in paths.iter().take(path_count as usize) {
        let mut src = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
        src.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
        src.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
        src.header.adapterId = path.sourceInfo.adapterId;
        src.header.id = path.sourceInfo.id;
        // SAFETY: `src.header` specifies exact struct type and size.
        if unsafe { DisplayConfigGetDeviceInfo(&mut src.header) } != ERROR_SUCCESS as i32 {
            continue;
        }
        if src.viewGdiDeviceName != mon_info.szDevice {
            continue;
        }

        let mut adv = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
        adv.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
        adv.header.size = size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32;
        adv.header.adapterId = path.targetInfo.adapterId;
        adv.header.id = path.targetInfo.id;
        // SAFETY: `adv.header` specifies exact struct type and size.
        if unsafe { DisplayConfigGetDeviceInfo(&mut adv.header) } == ERROR_SUCCESS as i32 {
            // Microsoft Learn bitfield layout for DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO:
            // bit 0: advancedColorSupported, bit 1: advancedColorEnabled,
            // bit 2: wideColorEnforced, bit 3: advancedColorForceDisabled.
            let bits = unsafe { adv.Anonymous.value };
            probe.hdr_supported = (bits & 0x1) != 0;
            probe.hdr_enabled = (bits & 0x2) != 0;
            probe.wide_color_enforced = (bits & 0x4) != 0;
            probe.force_disabled = (bits & 0x8) != 0;
            probe.bits_per_color_dc = adv.bitsPerColorChannel;
        }

        let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL::default();
        white.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL;
        white.header.size = size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32;
        white.header.adapterId = path.targetInfo.adapterId;
        white.header.id = path.targetInfo.id;
        // SAFETY: `white.header` specifies exact struct type and size.
        if unsafe { DisplayConfigGetDeviceInfo(&mut white.header) } == ERROR_SUCCESS as i32
            && white.SDRWhiteLevel > 0
        {
            probe.sdr_white_nits_dc = Some(white.SDRWhiteLevel as f32 * 80.0 / 1000.0);
        }
        break;
    }
    probe
}
