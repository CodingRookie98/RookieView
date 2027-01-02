// SPDX-License-Identifier: GPL-3.0-only
//! Windows-native archive platform adapters: registry tool discovery and Job Object child guard.

use std::path::PathBuf;

/// Discover external archive tools from Windows registry install locations.
///
/// Only queries `HKCU`/`HKLM` `Software\7-Zip` (`Path64`, `Path` → `7z.exe`) and
/// `Software\WinRAR` (`Path64`, `Path` → `UnRAR.exe`, never the interactive `WinRAR.exe` GUI).
/// Returns an empty list on non-Windows or when no valid install is recorded. Never panics.
pub fn discover_registry_archive_tools() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        windows_registry_tools()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(windows)]
fn windows_registry_tools() -> Vec<PathBuf> {
    use std::path::Path;
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let mut out: Vec<PathBuf> = Vec::new();
    let roots = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE];

    for root in roots {
        for value_name in ["Path64", "Path"] {
            if let Some(dir) = read_registry_string(root, "Software\\7-Zip", value_name) {
                push_candidate(&mut out, Path::new(dir.trim()).join("7z.exe"));
            }
        }
    }
    for root in roots {
        for value_name in ["Path64", "Path"] {
            if let Some(dir) = read_registry_string(root, "Software\\WinRAR", value_name) {
                push_candidate(&mut out, Path::new(dir.trim()).join("UnRAR.exe"));
            }
        }
    }
    out
}

#[cfg(windows)]
fn push_candidate(out: &mut Vec<PathBuf>, candidate: PathBuf) {
    if candidate.as_os_str().is_empty() {
        return;
    }
    if !out.contains(&candidate) {
        out.push(candidate);
    }
}

#[cfg(windows)]
fn read_registry_string(
    root: windows_sys::Win32::System::Registry::HKEY,
    subkey: &str,
    value_name: &str,
) -> Option<String> {
    use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::RRF_RT_REG_SZ;
    let subkey_wide: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let value_wide: Vec<u16> = value_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    const MAX_REGISTRY_BYTES: usize = 64 * 1024;
    let mut buffer = vec![0u16; 1024];
    let mut byte_len = (buffer.len() * std::mem::size_of::<u16>()) as u32;
    // SAFETY: pointers are valid for the duration of the call and buffer length matches byte_len.
    let mut status = unsafe {
        windows_sys::Win32::System::Registry::RegGetValueW(
            root,
            subkey_wide.as_ptr(),
            value_wide.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut byte_len,
        )
    };
    if status == ERROR_MORE_DATA {
        let required_bytes = byte_len as usize;
        if required_bytes == 0 || required_bytes > MAX_REGISTRY_BYTES {
            return None;
        }
        let required_units = required_bytes.div_ceil(std::mem::size_of::<u16>());
        buffer.resize(required_units, 0);
        byte_len = (buffer.len() * std::mem::size_of::<u16>()) as u32;
        // SAFETY: buffer has been resized to at least required_bytes and matches byte_len.
        status = unsafe {
            windows_sys::Win32::System::Registry::RegGetValueW(
                root,
                subkey_wide.as_ptr(),
                value_wide.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut byte_len,
            )
        };
    }
    if status != ERROR_SUCCESS {
        return None;
    }
    let char_len = (byte_len as usize / 2).min(buffer.len());
    let slice = &buffer[..char_len];
    let end = slice
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(slice.len());
    let text = String::from_utf16_lossy(&slice[..end]);
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Maximum per-process memory enforced inside the Windows Job Object (768 MiB, matching `rv-codec-host`).
pub const JOB_MEMORY_LIMIT_BYTES: usize = 768 * 1024 * 1024;

/// OS-level guard that attaches spawned archive extractor children to a Windows Job Object
/// (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY`).
///
/// The Job handle is intentionally retained inside the guard after [`attach`](rv_archive::ExternalChildGuard::attach)
/// returns; closing the Job handle immediately would terminate the freshly spawned child before
/// extraction completes. Exited process job handles are reclaimed opportunistically on subsequent
/// `attach` calls, and all remaining handles are closed when the guard is dropped.
#[derive(Debug, Default)]
pub struct ProcessJobGuard {
    #[cfg(windows)]
    jobs: std::sync::Mutex<Vec<ActiveJob>>,
}

impl ProcessJobGuard {
    /// Create a new guard with no active jobs.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of Job handles currently retained by the guard (diagnostics/tests).
    pub fn active_job_count(&self) -> usize {
        #[cfg(windows)]
        {
            match self.jobs.lock() {
                Ok(jobs) => jobs.len(),
                Err(poisoned) => poisoned.into_inner().len(),
            }
        }
        #[cfg(not(windows))]
        {
            0
        }
    }

    /// Reap Job handles whose attached process has already exited.
    #[cfg(windows)]
    fn reap_exited_jobs(&self) {
        const STILL_ACTIVE: u32 = 259;
        use windows_sys::Win32::System::Threading::GetExitCodeProcess;
        let mut jobs = match self.jobs.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        jobs.retain(|job| {
            // SAFETY: `job.process` remains live while `job` stays in `jobs`; returning `false`
            // drops `ActiveJob`, which closes both `job.handle` and `job.process` exactly once.
            let mut code: u32 = 0;
            unsafe { GetExitCodeProcess(job.process, &mut code) != 0 && code == STILL_ACTIVE }
        });
    }
}

#[cfg(windows)]
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};

#[cfg(windows)]
#[derive(Debug)]
struct OwnedHandle(HANDLE);

#[cfg(windows)]
impl OwnedHandle {
    fn into_raw(self) -> HANDLE {
        let raw = self.0;
        std::mem::forget(self);
        raw
    }
}

#[cfg(windows)]
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the raw handle is owned exclusively by this wrapper.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(windows)]
#[derive(Debug)]
struct ActiveJob {
    handle: HANDLE,
    process: HANDLE,
}

#[cfg(windows)]
// SAFETY: Job and process handles are opaque OS kernel handles valid across threads; all
// mutations are serialized through the owning `Mutex` inside `ProcessJobGuard`.
unsafe impl Send for ActiveJob {}

#[cfg(windows)]
impl Drop for ActiveJob {
    fn drop(&mut self) {
        // SAFETY: handles were created by CreateJobObjectW / OpenProcess and are closed once here.
        if !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
        }
        if !self.process.is_null() {
            unsafe {
                CloseHandle(self.process);
            }
        }
    }
}

#[cfg(windows)]
impl Drop for ProcessJobGuard {
    fn drop(&mut self) {
        let jobs = match self.jobs.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(poisoned) => {
                let mut guard = poisoned.into_inner();
                std::mem::take(&mut *guard)
            }
        };
        drop(jobs);
    }
}

impl rv_archive::external_rar::ExternalChildGuard for ProcessJobGuard {
    #[cfg(windows)]
    fn attach(&self, pid: u32) -> Result<(), String> {
        use std::mem::size_of;
        use windows_sys::Win32::Foundation::{GetLastError, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        };
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
        };

        self.reap_exited_jobs();

        // SAFETY: creates an unnamed Job Object with default security attributes.
        let job = unsafe { CreateJobObjectW(std::ptr::null_mut(), std::ptr::null_mut()) };
        if job.is_null() {
            // SAFETY: reads thread-local last error.
            let code = unsafe { GetLastError() };
            return Err(format!("CreateJobObjectW failed (Win32 error {code})"));
        }
        let job = OwnedHandle(job);

        // SAFETY: zero-initialized POD struct per Win32 documentation.
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY;
        info.ProcessMemoryLimit = JOB_MEMORY_LIMIT_BYTES;
        let info_len = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>())
            .map_err(|_| "JOBOBJECT_EXTENDED_LIMIT_INFORMATION size overflow".to_owned())?;
        // SAFETY: `active.handle` is valid and `info` points to `info_len` bytes of limit info.
        let set_ok = unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                info_len,
            )
        };
        if set_ok == 0 {
            // SAFETY: reads thread-local last error.
            let code = unsafe { GetLastError() };
            return Err(format!(
                "SetInformationJobObject failed (Win32 error {code})"
            ));
        }

        // SAFETY: `pid` was supplied by the caller after spawning a live child process.
        let process = unsafe {
            OpenProcess(
                PROCESS_SET_QUOTA | PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
                0,
                pid,
            )
        };
        if process.is_null() || process == INVALID_HANDLE_VALUE {
            // SAFETY: reads thread-local last error.
            let code = unsafe { GetLastError() };
            return Err(format!("OpenProcess({pid}) failed (Win32 error {code})"));
        }
        let process = OwnedHandle(process);
        // SAFETY: `job.0` is valid and `process.0` is the live child process handle.
        let assign_ok = unsafe { AssignProcessToJobObject(job.0, process.0) };
        if assign_ok == 0 {
            // SAFETY: reads thread-local last error.
            let code = unsafe { GetLastError() };
            return Err(format!(
                "AssignProcessToJobObject failed (Win32 error {code})"
            ));
        }

        let mut jobs = match self.jobs.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        jobs.push(ActiveJob {
            handle: job.into_raw(),
            process: process.into_raw(),
        });
        Ok(())
    }

    #[cfg(not(windows))]
    fn attach(&self, _pid: u32) -> Result<(), String> {
        Ok(())
    }
}
