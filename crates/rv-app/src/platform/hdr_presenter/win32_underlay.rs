// SPDX-License-Identifier: GPL-3.0-only
//! Route A Win32 unowned `WS_POPUP` underlay HWND and `SetWindowSubclass` listener.

use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, Once};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    ClientToScreen, MONITOR_DEFAULTTONEAREST, MonitorFromWindow,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, HTTRANSPARENT, IsIconic,
    IsWindowVisible, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SetWindowPos, ShowWindow, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_NCDESTROY, WM_NCHITTEST,
    WM_SHOWWINDOW, WM_WINDOWPOSCHANGED, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT, WS_POPUP,
};

const UNDERLAY_CLASS_NAME: &[u16] = &[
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
    b'U' as u16,
    b'n' as u16,
    b'd' as u16,
    b'e' as u16,
    b'r' as u16,
    b'l' as u16,
    b'a' as u16,
    b'y' as u16,
    0,
];

const SUBCLASS_ID: usize = 0x5256_4844_5232;

struct SubclassShared {
    underlay_hwnd: AtomicIsize,
    visible: AtomicBool,
    display_change_seq: AtomicU64,
    last_monitor: AtomicIsize,
}

impl SubclassShared {
    fn new(main_hwnd: HWND, underlay_hwnd: HWND) -> Self {
        // SAFETY: `main_hwnd` is the live host window.
        let initial_monitor =
            unsafe { MonitorFromWindow(main_hwnd, MONITOR_DEFAULTTONEAREST) } as isize;
        Self {
            underlay_hwnd: AtomicIsize::new(underlay_hwnd as isize),
            visible: AtomicBool::new(false),
            display_change_seq: AtomicU64::new(0),
            last_monitor: AtomicIsize::new(initial_monitor),
        }
    }
}

/// Owns the unowned `WS_POPUP` underlay HWND and its parent-window subclass hook.
///
/// Safety invariant: any `wgpu::Surface` targeting [`Self::underlay_hwnd`] MUST be dropped
/// before this struct is dropped (so `DestroyWindow` never invalidates a live DXGI swapchain).
pub(super) struct UnderlayWindow {
    main_hwnd: isize,
    underlay_hwnd: isize,
    shared: Arc<SubclassShared>,
    /// Raw pointer token transferred to `SetWindowSubclass` (`0` when not installed).
    /// Reclaimed either in `Drop` (iff `RemoveWindowSubclass != 0`) or in `WM_NCDESTROY`.
    subclass_ref_data: usize,
}

impl UnderlayWindow {
    pub(super) fn new(main_hwnd: isize) -> Result<Self, String> {
        if main_hwnd == 0 {
            return Err("main HWND is null".to_owned());
        }
        register_underlay_class();
        // SAFETY: Class is registered once above; unowned popup avoids focus stealing and OS
        // parent clipping so GPUI's Transparent main window composites cleanly over it.
        let underlay_hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                UNDERLAY_CLASS_NAME.as_ptr(),
                ptr::null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                ptr::null_mut(),
                ptr::null_mut(),
                GetModuleHandleW(ptr::null()),
                ptr::null(),
            )
        };
        if underlay_hwnd.is_null() {
            return Err(format!(
                "CreateWindowExW(underlay) failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        let shared = Arc::new(SubclassShared::new(main_hwnd as HWND, underlay_hwnd));
        let raw = Arc::into_raw(Arc::clone(&shared)) as usize;
        // SAFETY: `main_hwnd` belongs to the live GPUI window; `raw` is reclaimed in
        // `WM_NCDESTROY`, in `Drop` when `RemoveWindowSubclass != 0`, or below on failure.
        let ok = unsafe {
            SetWindowSubclass(
                main_hwnd as HWND,
                Some(main_subclass_proc),
                SUBCLASS_ID,
                raw,
            )
        };
        let subclass_ref_data = if ok == 0 {
            // SAFETY: Failed installation means the subclass proc will never receive `raw`.
            unsafe {
                let _ = Arc::from_raw(raw as *const SubclassShared);
            }
            0
        } else {
            raw
        };

        Ok(Self {
            main_hwnd,
            underlay_hwnd: underlay_hwnd as isize,
            shared,
            subclass_ref_data,
        })
    }

    pub(super) fn underlay_hwnd(&self) -> isize {
        self.underlay_hwnd
    }

    pub(super) fn display_change_seq(&self) -> u64 {
        self.shared.display_change_seq.load(Ordering::Acquire)
    }

    pub(super) fn is_visible(&self) -> bool {
        self.shared.visible.load(Ordering::Acquire)
    }

    pub(super) fn is_main_presentable(&self) -> bool {
        is_hwnd_presentable(self.main_hwnd as HWND)
    }

    /// Align the underlay HWND bounds to `main_hwnd`'s current monitor without toggling `SW_SHOW`/`SW_HIDE`.
    pub(super) fn sync_geometry_for_probe(&self) {
        if self.underlay_hwnd != 0 && self.main_hwnd != 0 {
            let _ = sync_underlay_pos(self.main_hwnd as HWND, self.underlay_hwnd as HWND, false);
        }
    }

    pub(super) fn sync_geometry(&mut self, ensure_shown: bool) -> Option<(u32, u32)> {
        if !self.is_main_presentable() {
            self.set_visible(false);
            return None;
        }
        let (w, h) = sync_underlay_pos(
            self.main_hwnd as HWND,
            self.underlay_hwnd as HWND,
            ensure_shown,
        )?;
        if ensure_shown {
            self.shared.visible.store(true, Ordering::Release);
        }
        Some((w, h))
    }

    pub(super) fn set_visible(&mut self, visible: bool) {
        let prev = self.shared.visible.swap(visible, Ordering::AcqRel);
        if prev == visible {
            return;
        }
        if self.underlay_hwnd != 0 {
            // SAFETY: `underlay_hwnd` stays alive until `Drop`.
            unsafe {
                let cmd = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
                let _ = ShowWindow(self.underlay_hwnd as HWND, cmd);
            }
        }
    }
}

impl Drop for UnderlayWindow {
    fn drop(&mut self) {
        self.shared.underlay_hwnd.store(0, Ordering::Release);
        self.shared.visible.store(false, Ordering::Release);
        if self.subclass_ref_data != 0 && self.main_hwnd != 0 {
            // SAFETY: Reclaim the leaked `Arc::into_raw` token iff `RemoveWindowSubclass`
            // actually removed the subclass (0 means `WM_NCDESTROY` already reclaimed it).
            let removed = unsafe {
                RemoveWindowSubclass(
                    self.main_hwnd as HWND,
                    Some(main_subclass_proc),
                    SUBCLASS_ID,
                )
            };
            if removed != 0 {
                // SAFETY: Subclass callback is detached and will never run again for `ref_data`.
                unsafe {
                    let _ = Arc::from_raw(self.subclass_ref_data as *const SubclassShared);
                }
            }
            self.subclass_ref_data = 0;
        }
        if self.underlay_hwnd != 0 {
            // SAFETY: Callers drop `wgpu::Surface` before dropping `UnderlayWindow`.
            unsafe {
                let _ = DestroyWindow(self.underlay_hwnd as HWND);
            }
            self.underlay_hwnd = 0;
        }
    }
}

fn register_underlay_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: Class name is static NUL-terminated UTF-16; hInstance is current exe.
        unsafe {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(underlay_wnd_proc),
                hInstance: GetModuleHandleW(ptr::null()),
                lpszClassName: UNDERLAY_CLASS_NAME.as_ptr(),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
        }
    });
}

unsafe extern "system" fn underlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCHITTEST {
        // Pass all pointer/wheel/context-menu hit tests cleanly to GPUI above.
        return HTTRANSPARENT as LRESULT;
    }
    // SAFETY: Standard default message handler.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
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
        // SAFETY: `ref_data` originates from `Arc::into_raw` in `UnderlayWindow::new` and stays
        // valid until `WM_NCDESTROY` reclaims it.
        let shared = unsafe { &*(ref_data as *const SubclassShared) };
        match msg {
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                // SAFETY: `hwnd` is the live subclassed window.
                let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) } as isize;
                if monitor != 0 {
                    shared.last_monitor.store(monitor, Ordering::Release);
                }
                shared.display_change_seq.fetch_add(1, Ordering::Release);
            }
            WM_SHOWWINDOW => {
                if wparam == 0 {
                    hide_underlay_from_subclass(shared);
                }
            }
            WM_WINDOWPOSCHANGED => {
                // SAFETY: `hwnd` is the live subclassed window.
                let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) } as isize;
                if monitor != 0 && shared.last_monitor.swap(monitor, Ordering::AcqRel) != monitor {
                    shared.display_change_seq.fetch_add(1, Ordering::Release);
                }
                if !is_hwnd_presentable(hwnd) {
                    hide_underlay_from_subclass(shared);
                } else {
                    let underlay = shared.underlay_hwnd.load(Ordering::Acquire) as HWND;
                    if !underlay.is_null() && shared.visible.load(Ordering::Acquire) {
                        let _ = sync_underlay_pos(hwnd, underlay, false);
                    }
                }
            }
            WM_NCDESTROY => {
                // SAFETY: Forward first, then detach subclass and drop the owning `Arc` only if
                // removal succeeds (guards against racing with `UnderlayWindow::drop`).
                let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
                let removed =
                    unsafe { RemoveWindowSubclass(hwnd, Some(main_subclass_proc), uid_subclass) };
                if removed != 0 {
                    unsafe {
                        let _ = Arc::from_raw(ref_data as *const SubclassShared);
                    }
                }
                return result;
            }
            _ => {}
        }
    }
    // SAFETY: Chain remaining messages to the original window procedure.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

fn is_hwnd_presentable(hwnd: HWND) -> bool {
    if hwnd.is_null() {
        return false;
    }
    // SAFETY: `hwnd` is checked non-null and belongs to the host window.
    unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
}

fn hide_underlay_from_subclass(shared: &SubclassShared) {
    shared.visible.store(false, Ordering::Release);
    let underlay = shared.underlay_hwnd.load(Ordering::Acquire) as HWND;
    if !underlay.is_null() {
        // SAFETY: `underlay` stays valid until `UnderlayWindow::drop` clears `underlay_hwnd`.
        unsafe {
            let _ = ShowWindow(underlay, SW_HIDE);
        }
    }
}

fn sync_underlay_pos(
    main_hwnd: HWND,
    underlay_hwnd: HWND,
    ensure_shown: bool,
) -> Option<(u32, u32)> {
    let mut rc = RECT::default();
    // SAFETY: Valid stack storage for `GetClientRect`.
    if unsafe { GetClientRect(main_hwnd, &mut rc) } == 0 {
        return None;
    }
    let width = rc.right - rc.left;
    let height = rc.bottom - rc.top;
    if width <= 0 || height <= 0 {
        return None;
    }
    let mut origin = POINT { x: 0, y: 0 };
    // SAFETY: Valid stack storage for `ClientToScreen`.
    if unsafe { ClientToScreen(main_hwnd, &mut origin) } == 0 {
        return None;
    }
    let mut flags = SWP_NOACTIVATE;
    if ensure_shown {
        flags |= SWP_SHOWWINDOW;
    }
    // Keep the unowned popup strictly immediately behind `main_hwnd` in Z-order.
    // SAFETY: Both HWNDs are valid; `SWP_NOACTIVATE` prevents focus stealing.
    let _ = unsafe {
        SetWindowPos(
            underlay_hwnd,
            main_hwnd,
            origin.x,
            origin.y,
            width,
            height,
            flags,
        )
    };
    Some((width as u32, height as u32))
}
