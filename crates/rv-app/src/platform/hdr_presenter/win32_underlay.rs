// SPDX-License-Identifier: GPL-3.0-only
//! Route A Win32 unowned `WS_POPUP` underlay HWND and `SetWindowSubclass` listener.

use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, Once};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, HTTRANSPARENT, IsIconic,
    IsWindowVisible, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SetWindowPos, ShowWindow, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_NCDESTROY, WM_NCHITTEST,
    WM_WINDOWPOSCHANGED, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    WS_POPUP,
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
}

impl SubclassShared {
    fn new(underlay_hwnd: HWND) -> Self {
        Self {
            underlay_hwnd: AtomicIsize::new(underlay_hwnd as isize),
            visible: AtomicBool::new(false),
            display_change_seq: AtomicU64::new(0),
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
    subclass_installed: bool,
    visible: bool,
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

        let shared = Arc::new(SubclassShared::new(underlay_hwnd));
        let raw = Arc::into_raw(Arc::clone(&shared)) as usize;
        // SAFETY: `main_hwnd` belongs to the live GPUI window; `raw` is reclaimed in
        // `WM_NCDESTROY` or immediately below if `SetWindowSubclass` fails.
        let ok = unsafe {
            SetWindowSubclass(
                main_hwnd as HWND,
                Some(main_subclass_proc),
                SUBCLASS_ID,
                raw,
            )
        };
        let subclass_installed = if ok == 0 {
            // SAFETY: Failed installation means the subclass proc will never receive `raw`.
            unsafe {
                let _ = Arc::from_raw(raw as *const SubclassShared);
            }
            false
        } else {
            true
        };

        Ok(Self {
            main_hwnd,
            underlay_hwnd: underlay_hwnd as isize,
            shared,
            subclass_installed,
            visible: false,
        })
    }

    pub(super) fn underlay_hwnd(&self) -> isize {
        self.underlay_hwnd
    }

    pub(super) fn display_change_seq(&self) -> u64 {
        self.shared.display_change_seq.load(Ordering::Acquire)
    }

    pub(super) fn is_main_presentable(&self) -> bool {
        // SAFETY: `main_hwnd` is the host window monitored by this underlay.
        unsafe {
            IsWindowVisible(self.main_hwnd as HWND) != 0 && IsIconic(self.main_hwnd as HWND) == 0
        }
    }

    pub(super) fn sync_geometry(&mut self, ensure_shown: bool) -> Option<(u32, u32)> {
        let (w, h) = sync_underlay_pos(
            self.main_hwnd as HWND,
            self.underlay_hwnd as HWND,
            ensure_shown,
        )?;
        if ensure_shown {
            self.visible = true;
            self.shared.visible.store(true, Ordering::Release);
        }
        Some((w, h))
    }

    pub(super) fn set_visible(&mut self, visible: bool) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        self.shared.visible.store(visible, Ordering::Release);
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
        if self.subclass_installed && self.main_hwnd != 0 {
            // SAFETY: Detach before dropping so callbacks stop before HWND destruction.
            unsafe {
                let _ = RemoveWindowSubclass(
                    self.main_hwnd as HWND,
                    Some(main_subclass_proc),
                    SUBCLASS_ID,
                );
            }
            self.subclass_installed = false;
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
                shared.display_change_seq.fetch_add(1, Ordering::Release);
            }
            WM_WINDOWPOSCHANGED => {
                shared.display_change_seq.fetch_add(1, Ordering::Release);
                let underlay = shared.underlay_hwnd.load(Ordering::Acquire) as HWND;
                if !underlay.is_null() && shared.visible.load(Ordering::Acquire) {
                    let _ = sync_underlay_pos(hwnd, underlay, false);
                }
            }
            WM_NCDESTROY => {
                // SAFETY: Forward first, then detach subclass and drop the owning `Arc`.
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
    // SAFETY: Chain remaining messages to the original window procedure.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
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
