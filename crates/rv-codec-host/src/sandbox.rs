// SPDX-License-Identifier: GPL-3.0-only
//! Parent-side sandboxed process runner (`CodecHostClient`) with Job Object / `rlimit` isolation and timeouts.

use std::fmt;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use crate::protocol::{
    HostRequest, HostResponse, MAX_RESPONSE_DATA_BYTES, ProtocolError, RequestKind, ResponseStatus,
};

/// Default timeout for full RAW decode (15 seconds).
pub const DEFAULT_DECODE_FULL_TIMEOUT: Duration = Duration::from_secs(15);
/// Default timeout for RAW thumbnail extraction (5 seconds).
pub const DEFAULT_DECODE_THUMB_TIMEOUT: Duration = Duration::from_secs(5);
/// Default timeout for header/library probe requests (2 seconds).
pub const DEFAULT_PROBE_TIMEOUT: Duration = Duration::from_secs(2);
/// Per-process memory limit enforced via Windows Job Object and Unix `RLIMIT_AS` (768 MiB).
pub const SANDBOX_MEMORY_LIMIT_BYTES: usize = 768 * 1024 * 1024;

/// Structured errors returned by [`CodecHostClient`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostError {
    MissingHostBinary(String),
    MissingLibrary(String),
    Timeout,
    Crashed(String),
    TooLarge(String),
    Decode(String),
    Unsupported(String),
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingHostBinary(msg) => write!(f, "RAW host binary missing: {msg}"),
            Self::MissingLibrary(msg) => write!(f, "RAW decoder library missing: {msg}"),
            Self::Timeout => write!(f, "RAW decoder host timed out"),
            Self::Crashed(msg) => write!(f, "RAW decoder host crashed: {msg}"),
            Self::TooLarge(msg) => write!(f, "RAW image exceeds limits: {msg}"),
            Self::Decode(msg) => write!(f, "RAW decode error: {msg}"),
            Self::Unsupported(msg) => write!(f, "RAW unsupported: {msg}"),
        }
    }
}

impl std::error::Error for HostError {}

/// Configuration for [`CodecHostClient`].
#[derive(Debug, Clone)]
pub struct CodecHostConfig {
    pub host_binary: Option<PathBuf>,
    pub decode_full_timeout: Duration,
    pub decode_thumb_timeout: Duration,
    pub probe_timeout: Duration,
    #[cfg(debug_assertions)]
    pub library_path_override: Option<PathBuf>,
    #[cfg(debug_assertions)]
    pub test_fault: Option<String>,
}

impl Default for CodecHostConfig {
    fn default() -> Self {
        Self {
            host_binary: None,
            decode_full_timeout: DEFAULT_DECODE_FULL_TIMEOUT,
            decode_thumb_timeout: DEFAULT_DECODE_THUMB_TIMEOUT,
            probe_timeout: DEFAULT_PROBE_TIMEOUT,
            #[cfg(debug_assertions)]
            library_path_override: None,
            #[cfg(debug_assertions)]
            test_fault: None,
        }
    }
}

impl CodecHostConfig {
    fn timeout_for(&self, kind: RequestKind) -> Duration {
        match kind {
            RequestKind::DecodeFull => self.decode_full_timeout,
            RequestKind::DecodeThumb => self.decode_thumb_timeout,
            RequestKind::ProbeHeader | RequestKind::ProbeLibrary => self.probe_timeout,
        }
    }
}

/// Parent-side client that launches `rv-codec-host` inside OS resource limits and enforces wall-clock timeouts.
#[derive(Debug, Clone, Default)]
pub struct CodecHostClient {
    config: CodecHostConfig,
}

impl CodecHostClient {
    /// Construct a client with the given configuration.
    pub fn new(config: CodecHostConfig) -> Self {
        Self { config }
    }

    /// Resolve the default `rv-codec-host` executable path adjacent to the current executable.
    pub fn default_host_binary() -> Result<PathBuf, HostError> {
        let exe = std::env::current_exe().map_err(|err| {
            HostError::MissingHostBinary(format!("failed to resolve current executable: {err}"))
        })?;
        let dir = exe.parent().ok_or_else(|| {
            HostError::MissingHostBinary("current executable has no parent directory".to_owned())
        })?;
        Ok(dir.join(host_binary_filename()))
    }

    /// Execute one request in an isolated `rv-codec-host` child process.
    pub fn execute(&self, request: &HostRequest) -> Result<HostResponse, HostError> {
        let host_bin = match &self.config.host_binary {
            Some(path) => path.clone(),
            None => Self::default_host_binary()?,
        };
        if !host_bin.is_file() {
            return Err(HostError::MissingHostBinary(format!(
                "executable not found: {}",
                host_bin.display()
            )));
        }

        let mut cmd = Command::new(&host_bin);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(debug_assertions)]
        {
            if let Some(lib_path) = &self.config.library_path_override {
                cmd.arg("--library-path").arg(lib_path);
            }
            if let Some(fault) = &self.config.test_fault {
                cmd.arg(format!("--test-fault={fault}"));
            }
        }

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn().map_err(|err| {
            HostError::MissingHostBinary(format!("failed to spawn {}: {err}", host_bin.display()))
        })?;

        let _job_guard = match attach_process_sandbox(&mut child) {
            Ok(guard) => guard,
            Err(err) => {
                kill_and_reap(&mut child);
                return Err(err);
            }
        };

        let Some(mut child_stdin) = child.stdin.take() else {
            kill_and_reap(&mut child);
            return Err(HostError::Crashed(
                "child stdin pipe was unavailable".to_owned(),
            ));
        };
        let Some(mut child_stdout) = child.stdout.take() else {
            kill_and_reap(&mut child);
            return Err(HostError::Crashed(
                "child stdout pipe was unavailable".to_owned(),
            ));
        };
        let child_stderr = child.stderr.take();

        let req_clone = request.clone();
        let writer_handle = std::thread::spawn(move || -> Result<(), ProtocolError> {
            let res = req_clone.write_to(&mut child_stdin);
            drop(child_stdin);
            res
        });

        let (tx, rx) = mpsc::channel();
        let reader_handle = std::thread::spawn(move || {
            let res = HostResponse::read_from(&mut child_stdout);
            drop(child_stdout);
            let _ = tx.send(res);
        });

        let stderr_handle = std::thread::spawn(move || -> String {
            let mut buf = String::new();
            if let Some(mut err_pipe) = child_stderr {
                let mut limited = err_pipe.by_ref().take(4096);
                let _ = limited.read_to_string(&mut buf);
            }
            buf
        });

        let timeout = self.config.timeout_for(request.kind);
        let read_result = match rx.recv_timeout(timeout) {
            Ok(res) => res,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                kill_and_reap(&mut child);
                let _ = writer_handle.join();
                let _ = reader_handle.join();
                let _ = stderr_handle.join();
                return Err(HostError::Timeout);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                kill_and_reap(&mut child);
                let _ = writer_handle.join();
                let _ = reader_handle.join();
                let stderr_text = stderr_handle.join().unwrap_or_default();
                return Err(HostError::Crashed(format_crash_detail(
                    None,
                    &stderr_text,
                    "response channel disconnected",
                )));
            }
        };

        let status = child.wait().ok();
        let writer_res = writer_handle.join();
        let _ = reader_handle.join();
        let stderr_text = stderr_handle.join().unwrap_or_default();

        match read_result {
            Ok(resp) => {
                if let Some(exit) = status
                    && !exit.success()
                {
                    return Err(HostError::Crashed(format_crash_detail(
                        Some(exit),
                        &stderr_text,
                        "non-zero exit after response",
                    )));
                }
                validate_response_against_request(request, resp)
            }
            Err(proto_err) => {
                let writer_note = match writer_res {
                    Ok(Err(write_err)) => format!("; stdin write error: {write_err}"),
                    _ => String::new(),
                };
                match proto_err {
                    ProtocolError::LimitExceeded(msg) => Err(HostError::TooLarge(msg)),
                    ProtocolError::InvalidFrame(msg) => Err(HostError::Crashed(format!(
                        "{}{writer_note}",
                        format_crash_detail(status, &stderr_text, &msg)
                    ))),
                    ProtocolError::Io(io_err) => Err(HostError::Crashed(format!(
                        "{}{writer_note}",
                        format_crash_detail(status, &stderr_text, &io_err.to_string())
                    ))),
                }
            }
        }
    }
}

fn validate_response_against_request(
    request: &HostRequest,
    resp: HostResponse,
) -> Result<HostResponse, HostError> {
    match resp.status {
        ResponseStatus::OkRgba
        | ResponseStatus::OkJpegThumb
        | ResponseStatus::OkHeader
        | ResponseStatus::OkLibraryInfo => {
            if resp.data.len() > MAX_RESPONSE_DATA_BYTES {
                return Err(HostError::TooLarge(format!(
                    "response data {} bytes exceeds max {MAX_RESPONSE_DATA_BYTES}",
                    resp.data.len()
                )));
            }
            if matches!(
                resp.status,
                ResponseStatus::OkRgba | ResponseStatus::OkHeader
            ) {
                if request.max_dim > 0
                    && (resp.width > request.max_dim || resp.height > request.max_dim)
                {
                    return Err(HostError::TooLarge(format!(
                        "response dimensions {}x{} exceed max {}",
                        resp.width, resp.height, request.max_dim
                    )));
                }
                if let Some(px) = (resp.width as u64).checked_mul(resp.height as u64) {
                    if request.max_pixels > 0 && px > request.max_pixels {
                        return Err(HostError::TooLarge(format!(
                            "response pixel count {px} exceeds max {}",
                            request.max_pixels
                        )));
                    }
                } else {
                    return Err(HostError::TooLarge(
                        "response dimensions overflow pixel count".to_owned(),
                    ));
                }
            }
            if request.max_alloc_bytes > 0 && (resp.data.len() as u64) > request.max_alloc_bytes {
                return Err(HostError::TooLarge(format!(
                    "response data {} bytes exceeds request max_alloc_bytes {}",
                    resp.data.len(),
                    request.max_alloc_bytes
                )));
            }
            Ok(resp)
        }
        ResponseStatus::ErrMissingLibrary => Err(HostError::MissingLibrary(resp.detail)),
        ResponseStatus::ErrTooLarge => Err(HostError::TooLarge(resp.detail)),
        ResponseStatus::ErrDecode => Err(HostError::Decode(resp.detail)),
        ResponseStatus::ErrUnsupported => Err(HostError::Unsupported(resp.detail)),
    }
}

fn kill_and_reap(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn format_crash_detail(
    status: Option<std::process::ExitStatus>,
    stderr_text: &str,
    fallback: &str,
) -> String {
    let status_part = match status {
        Some(st) => format!("exit status {st}"),
        None => "terminated".to_owned(),
    };
    let trimmed_err = stderr_text.trim();
    if trimmed_err.is_empty() {
        format!("{status_part}: {fallback}")
    } else {
        format!("{status_part}: {fallback} ({trimmed_err})")
    }
}

fn host_binary_filename() -> &'static str {
    #[cfg(windows)]
    {
        "rv-codec-host.exe"
    }
    #[cfg(not(windows))]
    {
        "rv-codec-host"
    }
}

#[cfg(windows)]
struct JobObjectGuard {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl Drop for JobObjectGuard {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        if !self.handle.is_null() {
            // SAFETY: `self.handle` was created by `CreateJobObjectW` and is closed once after child exit.
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(windows)]
fn attach_process_sandbox(child: &mut Child) -> Result<JobObjectGuard, HostError> {
    use std::mem::size_of;
    use std::os::windows::io::AsRawHandle;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };

    // SAFETY: creates an unnamed Job Object with default security attributes.
    let job = unsafe { CreateJobObjectW(null_mut(), null_mut()) };
    if job.is_null() {
        // SAFETY: reads thread-local last error.
        let code = unsafe { GetLastError() };
        return Err(HostError::Crashed(format!(
            "CreateJobObjectW failed (Win32 error {code})"
        )));
    }
    let guard = JobObjectGuard { handle: job };

    // SAFETY: zero-initialized POD struct per Win32 documentation.
    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    info.BasicLimitInformation.LimitFlags =
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY;
    info.ProcessMemoryLimit = SANDBOX_MEMORY_LIMIT_BYTES;

    let info_len =
        u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>()).map_err(|_| {
            HostError::Crashed("JOBOBJECT_EXTENDED_LIMIT_INFORMATION size overflow".to_owned())
        })?;

    // SAFETY: `job` is valid and `info` points to `info_len` bytes of initialized limit info.
    let set_ok = unsafe {
        SetInformationJobObject(
            guard.handle,
            JobObjectExtendedLimitInformation,
            (&raw const info).cast(),
            info_len,
        )
    };
    if set_ok == 0 {
        // SAFETY: reads thread-local last error.
        let code = unsafe { GetLastError() };
        return Err(HostError::Crashed(format!(
            "SetInformationJobObject failed (Win32 error {code})"
        )));
    }

    let process_handle = child.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE;
    // SAFETY: `guard.handle` is valid and `process_handle` is the live spawned child handle.
    let assign_ok = unsafe { AssignProcessToJobObject(guard.handle, process_handle) };
    if assign_ok == 0 {
        // SAFETY: reads thread-local last error.
        let code = unsafe { GetLastError() };
        return Err(HostError::Crashed(format!(
            "AssignProcessToJobObject failed (Win32 error {code})"
        )));
    }

    Ok(guard)
}

#[cfg(not(windows))]
struct JobObjectGuard;

#[cfg(not(windows))]
fn attach_process_sandbox(_child: &mut Child) -> Result<JobObjectGuard, HostError> {
    // Unix resource limits (`RLIMIT_AS`, `RLIMIT_CORE`) are applied inside the child entrypoint on startup.
    Ok(JobObjectGuard)
}
