// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.0 OS clipboard image export: Windows PNG + CF_DIB dual formats, Linux wl-copy/xclip PNG.

use std::fmt;
use std::path::PathBuf;

#[cfg(target_os = "linux")]
use std::io::Write;

/// Linux clipboard tool used to publish a PNG image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardTool {
    /// Wayland clipboard tool (wl-copy --type image/png).
    WlCopy,
    /// X11 clipboard tool (xclip -selection clipboard -t image/png -i).
    Xclip,
}

impl ClipboardTool {
    /// Program name resolved on PATH.
    pub const fn program(self) -> &'static str {
        match self {
            Self::WlCopy => "wl-copy",
            Self::Xclip => "xclip",
        }
    }

    /// Command-line arguments that make the tool read PNG bytes from stdin.
    pub const fn args(self) -> &'static [&'static str] {
        match self {
            Self::WlCopy => &["--type", "image/png"],
            Self::Xclip => &["-selection", "clipboard", "-t", "image/png", "-i"],
        }
    }
}

/// Structured failure returned by [`copy_image_to_clipboard`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardError {
    /// The provided RGBA8 dimensions or buffer could not be encoded.
    InvalidImage(String),
    /// The system clipboard could not be opened or locked.
    Unavailable(String),
    /// Allocating global memory for a clipboard payload failed.
    AllocationFailed { bytes: usize },
    /// Locking the allocated global memory block failed.
    LockFailed,
    /// Registering the PNG clipboard format failed.
    RegisterFormatFailed,
    /// Clearing the clipboard before publishing failed.
    EmptyClipboardFailed,
    /// SetClipboardData rejected one of the formats; the caller-owned buffer is freed.
    SetClipboardDataFailed { format: &'static str },
    /// Neither wl-copy nor xclip is available on PATH.
    NoClipboardTool,
    /// A Linux clipboard tool exited unsuccessfully.
    ToolFailed {
        tool: &'static str,
        status: Option<i32>,
        stderr: String,
    },
    /// The current platform has no clipboard image implementation.
    UnsupportedPlatform,
}

impl fmt::Display for ClipboardError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidImage(message) => {
                write!(formatter, "invalid image for clipboard: {message}")
            }
            Self::Unavailable(message) => write!(formatter, "clipboard unavailable: {message}"),
            Self::AllocationFailed { bytes } => write!(
                formatter,
                "failed to allocate {bytes} bytes of clipboard global memory"
            ),
            Self::LockFailed => formatter.write_str("failed to lock clipboard global memory"),
            Self::RegisterFormatFailed => {
                formatter.write_str("failed to register the PNG clipboard format")
            }
            Self::EmptyClipboardFailed => formatter.write_str("failed to clear the clipboard"),
            Self::SetClipboardDataFailed { format } => {
                write!(formatter, "failed to publish {format} clipboard data")
            }
            Self::NoClipboardTool => formatter.write_str(
                "no Linux clipboard tool available: install wl-copy (Wayland) or xclip (X11)",
            ),
            Self::ToolFailed {
                tool,
                status,
                stderr,
            } => {
                if stderr.is_empty() {
                    write!(
                        formatter,
                        "clipboard tool {tool} failed (status {status:?})"
                    )
                } else {
                    write!(
                        formatter,
                        "clipboard tool {tool} failed (status {status:?}): {stderr}"
                    )
                }
            }
            Self::UnsupportedPlatform => {
                formatter.write_str("clipboard image copy is not supported on this platform")
            }
        }
    }
}

impl std::error::Error for ClipboardError {}

/// Copy an RGBA8 image to the OS clipboard as PNG.
///
/// On Windows both the registered PNG format (alpha preserved) and CF_DIB are published
/// from HGLOBAL blocks owned by the clipboard after a successful SetClipboardData.
/// On Linux the PNG bytes are piped to wl-copy on Wayland or xclip on X11.
///
/// # Errors
///
/// Returns [`ClipboardError::InvalidImage`] before touching the clipboard when the RGBA8
/// input cannot be encoded, and structured platform/tool failures otherwise.
pub fn copy_image_to_clipboard(
    width: u32,
    height: u32,
    rgba8: &[u8],
) -> Result<(), ClipboardError> {
    let png = rv_image::encode::encode_png_rgba8(width, height, rgba8)
        .map_err(|err| ClipboardError::InvalidImage(err.to_string()))?;
    #[cfg(target_os = "windows")]
    {
        windows_clipboard::copy_png_and_dib(&png, width, height, rgba8)
    }
    #[cfg(target_os = "linux")]
    {
        let wayland = std::env::var_os("WAYLAND_DISPLAY");
        let path_env = std::env::var_os("PATH");
        let tool = resolve_linux_clipboard_tool(wayland.as_deref(), path_env.as_deref())?;
        run_linux_tool(tool, &png)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = png;
        Err(ClipboardError::UnsupportedPlatform)
    }
}

fn executable_on_path(program: &str, path_env: Option<&std::ffi::OsStr>) -> bool {
    let Some(path_env) = path_env else {
        return false;
    };
    for directory in std::env::split_paths(path_env) {
        let directory = if directory.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            directory
        };
        let candidate = directory.join(program);
        let Ok(metadata) = std::fs::metadata(&candidate) else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o111 == 0 {
                continue;
            }
        }
        return true;
    }
    false
}

/// Choose the Linux clipboard tool for the current session environment.
///
/// Prefers wl-copy when WAYLAND_DISPLAY is non-empty, otherwise xclip; falls back to the
/// other tool when the preferred executable is absent from PATH. Returns
/// [`ClipboardError::NoClipboardTool`] when neither tool is available.
pub fn resolve_linux_clipboard_tool(
    wayland_display: Option<&std::ffi::OsStr>,
    path_env: Option<&std::ffi::OsStr>,
) -> Result<ClipboardTool, ClipboardError> {
    let wayland = wayland_display.is_some_and(|value| !value.is_empty());
    let candidates = if wayland {
        [ClipboardTool::WlCopy, ClipboardTool::Xclip]
    } else {
        [ClipboardTool::Xclip, ClipboardTool::WlCopy]
    };
    for tool in candidates {
        if executable_on_path(tool.program(), path_env) {
            return Ok(tool);
        }
    }
    Err(ClipboardError::NoClipboardTool)
}

#[cfg(target_os = "linux")]
fn run_linux_tool(tool: ClipboardTool, png: &[u8]) -> Result<(), ClipboardError> {
    use std::process::{Command, Stdio};

    let mut child = Command::new(tool.program())
        .args(tool.args())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| ClipboardError::ToolFailed {
            tool: tool.program(),
            status: None,
            stderr: err.to_string(),
        })?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(png);
    }
    let output = child
        .wait_with_output()
        .map_err(|err| ClipboardError::ToolFailed {
            tool: tool.program(),
            status: None,
            stderr: err.to_string(),
        })?;
    if output.status.success() {
        return Ok(());
    }
    Err(ClipboardError::ToolFailed {
        tool: tool.program(),
        status: output.status.code(),
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
    })
}

#[cfg(target_os = "windows")]
mod windows_clipboard {
    use std::ptr;

    use windows_sys::Win32::Foundation::{GlobalFree, HGLOBAL};
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };

    use super::ClipboardError;

    /// Standard CF_DIB clipboard format identifier (Win32 System::Ole::CF_DIB).
    const CF_DIB_FORMAT: u32 = 8;
    /// NUL-terminated UTF-16 name for the registered "PNG" clipboard format.
    const PNG_FORMAT_NAME: [u16; 4] = [b'P' as u16, b'N' as u16, b'G' as u16, 0];
    const OPEN_ATTEMPTS: usize = 20;
    const OPEN_RETRY_DELAY_MS: u64 = 5;

    /// RAII guard that closes the clipboard on every exit path after OpenClipboard succeeds.
    struct ClipboardSession;

    impl ClipboardSession {
        fn open() -> Result<Self, ClipboardError> {
            for attempt in 0..OPEN_ATTEMPTS {
                // SAFETY: a null HWND opens the clipboard with no owner window; the returned
                // guard closes it. OpenClipboard only associates the calling thread.
                if unsafe { OpenClipboard(ptr::null_mut()) } != 0 {
                    return Ok(Self);
                }
                if attempt + 1 < OPEN_ATTEMPTS {
                    std::thread::sleep(std::time::Duration::from_millis(OPEN_RETRY_DELAY_MS));
                }
            }
            Err(ClipboardError::Unavailable(
                "OpenClipboard failed after retries".to_owned(),
            ))
        }
    }

    impl Drop for ClipboardSession {
        fn drop(&mut self) {
            // SAFETY: this guard exists only after a successful OpenClipboard on this thread.
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    /// Owns an HGLOBAL until SetClipboardData succeeds, then transfers ownership to Windows.
    struct GlobalBuffer {
        handle: HGLOBAL,
        owned: bool,
    }

    impl GlobalBuffer {
        fn copy_from(bytes: &[u8]) -> Result<Self, ClipboardError> {
            // SAFETY: GlobalAlloc with GMEM_MOVEABLE returns a movable HGLOBAL or null.
            let handle = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) };
            if handle.is_null() {
                return Err(ClipboardError::AllocationFailed { bytes: bytes.len() });
            }
            // From here on Drop frees the block unless ownership is transferred.
            let guard = Self {
                handle,
                owned: true,
            };
            // SAFETY: handle is a live GMEM_MOVEABLE allocation from GlobalAlloc.
            let locked = unsafe { GlobalLock(guard.handle) };
            if locked.is_null() {
                return Err(ClipboardError::LockFailed);
            }
            // SAFETY: GlobalLock returned a writable pointer to at least bytes.len() bytes,
            // and the source/destination do not overlap (separate heap allocations).
            unsafe {
                ptr::copy_nonoverlapping(bytes.as_ptr(), locked.cast::<u8>(), bytes.len());
            }
            // SAFETY: balances the matching GlobalLock above; the block remains ours.
            let _ = unsafe { GlobalUnlock(guard.handle) };
            Ok(guard)
        }

        fn publish(mut self, format: u32, label: &'static str) -> Result<(), ClipboardError> {
            // SAFETY: the clipboard is open on this thread and self.handle is a movable
            // HGLOBAL. On success Windows owns the memory; on failure self still owns it.
            let published = unsafe { SetClipboardData(format, self.handle) };
            if published.is_null() {
                return Err(ClipboardError::SetClipboardDataFailed { format: label });
            }
            self.owned = false;
            Ok(())
        }
    }

    impl Drop for GlobalBuffer {
        fn drop(&mut self) {
            if self.owned && !self.handle.is_null() {
                // SAFETY: the block was allocated with GlobalAlloc and never transferred.
                unsafe {
                    let _ = GlobalFree(self.handle);
                }
            }
        }
    }

    pub(super) fn copy_png_and_dib(
        png: &[u8],
        width: u32,
        height: u32,
        rgba8: &[u8],
    ) -> Result<(), ClipboardError> {
        let dib = rv_image::encode::encode_cf_dib_rgba8(width, height, rgba8)
            .map_err(|err| ClipboardError::InvalidImage(err.to_string()))?;
        // SAFETY: PNG_FORMAT_NAME is a static NUL-terminated UTF-16 string.
        let png_format = unsafe { RegisterClipboardFormatW(PNG_FORMAT_NAME.as_ptr()) };
        if png_format == 0 {
            return Err(ClipboardError::RegisterFormatFailed);
        }

        let _session = ClipboardSession::open()?;
        let result = (|| -> Result<(), ClipboardError> {
            // SAFETY: the clipboard is open on this thread.
            if unsafe { EmptyClipboard() } == 0 {
                return Err(ClipboardError::EmptyClipboardFailed);
            }
            GlobalBuffer::copy_from(png)?.publish(png_format, "PNG")?;
            GlobalBuffer::copy_from(&dib)?.publish(CF_DIB_FORMAT, "CF_DIB")?;
            Ok(())
        })();
        if result.is_err() {
            // SAFETY: still inside the open clipboard session; clearing releases any format
            // already published as well as buffers whose publish call failed.
            unsafe {
                let _ = EmptyClipboard();
            }
        }
        result
    }
}
