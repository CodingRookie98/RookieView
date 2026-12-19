// SPDX-License-Identifier: GPL-3.0-only
//! Console reattachment for Windows GUI-subsystem release builds.

/// Reattaches stdout/stderr to the launching terminal when one exists.
///
/// Release builds target the Windows GUI subsystem so Explorer launches never
/// flash a console window. Terminal invocations (`rookieview.exe --version`, or
/// running the viewer from a shell) still need their inherited console output,
/// so this attaches to the parent console when possible. Redirected handles are
/// left untouched, which keeps `Start-Process -RedirectStandardOutput` captures
/// working. Double-click launches have no parent console and remain detached.
#[cfg(all(windows, not(debug_assertions)))]
pub fn attach_parent_console() {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const STD_OUTPUT_HANDLE: u32 = -11_i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12_i32 as u32;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    const OPEN_EXISTING: u32 = 3;
    const INVALID_HANDLE_VALUE: *mut c_void = -1_isize as *mut c_void;
    const CONOUT: [u16; 8] = [
        b'C' as u16,
        b'O' as u16,
        b'N' as u16,
        b'O' as u16,
        b'U' as u16,
        b'T' as u16,
        b'$' as u16,
        0,
    ];

    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
        fn GetStdHandle(std_handle: u32) -> *mut c_void;
        fn SetStdHandle(std_handle: u32, handle: *mut c_void) -> i32;
        fn CreateFileW(
            file_name: *const u16,
            desired_access: u32,
            share_mode: u32,
            security_attributes: *mut c_void,
            creation_disposition: u32,
            flags_and_attributes: u32,
            template_file: *mut c_void,
        ) -> *mut c_void;
    }

    fn is_valid(handle: *mut c_void) -> bool {
        !handle.is_null() && handle != INVALID_HANDLE_VALUE
    }

    fn bind_if_missing(std_handle: u32) {
        // SAFETY: Both calls only read/bind this process's standard handle slot.
        unsafe {
            if is_valid(GetStdHandle(std_handle)) {
                return;
            }
            let conout = CreateFileW(
                CONOUT.as_ptr(),
                GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null_mut(),
                OPEN_EXISTING,
                0,
                null_mut(),
            );
            if is_valid(conout) {
                SetStdHandle(std_handle, conout);
            }
        }
    }

    // SAFETY: `AttachConsole` only associates this process with its parent's
    // console; failing when no parent console exists is the expected case.
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } == 0 {
        return;
    }
    bind_if_missing(STD_OUTPUT_HANDLE);
    bind_if_missing(STD_ERROR_HANDLE);
}

/// No-op outside Windows GUI-subsystem release builds.
#[cfg(not(all(windows, not(debug_assertions))))]
pub fn attach_parent_console() {}
