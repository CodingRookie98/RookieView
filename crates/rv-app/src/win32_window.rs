// SPDX-License-Identifier: GPL-3.0-only
//! Minimal Win32 window actions used by the rv-app composition root.

use std::ffi::c_void;

unsafe extern "system" {
    fn GetActiveWindow() -> *mut c_void;
    fn SetWindowPos(
        hwnd: *mut c_void,
        after: *mut c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn ShowWindowAsync(hwnd: *mut c_void, cmd_show: i32) -> i32;
}

pub(super) fn set_always_on_top(on_top: bool) {
    let insert_after = if on_top { -1_isize } else { -2_isize } as *mut c_void;
    // SAFETY: `GetActiveWindow` returns either null or the calling UI thread's active HWND.
    unsafe {
        let hwnd = GetActiveWindow();
        if !hwnd.is_null() {
            let _ = SetWindowPos(hwnd, insert_after, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010);
        }
    }
}

pub(super) fn toggle_maximize(currently_maximized: bool) {
    // SAFETY: `GetActiveWindow` returns either null or the calling UI thread's active HWND.
    unsafe {
        let hwnd = GetActiveWindow();
        if !hwnd.is_null() {
            let _ = ShowWindowAsync(hwnd, if currently_maximized { 1 } else { 3 });
        }
    }
}
