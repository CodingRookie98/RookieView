// SPDX-License-Identifier: GPL-3.0-only
//! OS shell launchers for directories, file managers, external URLs, and image editors.

use std::fmt;
use std::path::{Path, PathBuf};

/// Open a local directory in the OS file manager (`explorer.exe` / `xdg-open`).
pub fn open_directory_in_os(dir: &Path) {
    open_external_target(&dir.as_os_str().to_string_lossy());
}

/// Reveal `path` in the OS file manager (`explorer.exe /select,` on Windows, `xdg-open` elsewhere).
pub fn reveal_in_file_manager(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        let arg = format!("/select,{}", path.display());
        let _ = std::process::Command::new("explorer.exe").arg(arg).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(parent) = path.parent() {
            let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
        }
    }
}

/// Open a file path or URL with the OS shell association.
pub fn open_external_target(target: &str) {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        use std::os::windows::ffi::OsStrExt;

        const SW_SHOWNORMAL: i32 = 1;

        #[link(name = "shell32")]
        unsafe extern "system" {
            fn ShellExecuteW(
                hwnd: *mut c_void,
                operation: *const u16,
                file: *const u16,
                parameters: *const u16,
                directory: *const u16,
                show_cmd: i32,
            ) -> *mut c_void;
        }

        let op: Vec<u16> = std::ffi::OsStr::new("open")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let file: Vec<u16> = std::ffi::OsStr::new(target)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: `op` and `file` are NUL-terminated UTF-16 strings alive across the call;
        // `ShellExecuteW` invokes the Shell association directly with zero `cmd.exe` parsing.
        unsafe {
            let _ = ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("xdg-open").arg(target).spawn();
    }
}

/// Error returned by [`launch_external_editor`].
#[derive(Debug)]
pub enum ExternalEditorError {
    /// The configured editor is empty, missing, or not an executable file.
    InvalidEditor(PathBuf),
    /// Spawning the editor process failed.
    Spawn {
        /// Editor executable path that was spawned.
        editor: PathBuf,
        /// Underlying I/O error.
        source: std::io::Error,
    },
}

impl fmt::Display for ExternalEditorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEditor(path) => write!(
                formatter,
                "external editor is missing or not executable: {}",
                path.display()
            ),
            Self::Spawn { editor, source } => {
                write!(
                    formatter,
                    "failed to launch editor {}: {source}",
                    editor.display()
                )
            }
        }
    }
}

impl std::error::Error for ExternalEditorError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidEditor(_) => None,
            Self::Spawn { source, .. } => Some(source),
        }
    }
}

/// Launch an external image editor directly with `image_path` as a single argument.
///
/// Verifies that `editor` is an existing file (and executable on Unix) before spawning.
/// The process is started via `Command::new(editor).arg(image_path)` without any shell,
/// argument splitting, or shell interpolation, so spaces and metacharacters in the image
/// path reach the editor verbatim. The spawned child is reaped on a background thread.
///
/// # Errors
///
/// Returns [`ExternalEditorError::InvalidEditor`] when the editor path is empty, missing,
/// not a regular file, or not executable on Unix, and [`ExternalEditorError::Spawn`] when
/// the OS rejects the direct spawn.
pub fn launch_external_editor(editor: &Path, image_path: &Path) -> Result<(), ExternalEditorError> {
    if editor.as_os_str().is_empty() {
        return Err(ExternalEditorError::InvalidEditor(editor.to_path_buf()));
    }
    let metadata = std::fs::metadata(editor)
        .map_err(|_| ExternalEditorError::InvalidEditor(editor.to_path_buf()))?;
    if !metadata.is_file() {
        return Err(ExternalEditorError::InvalidEditor(editor.to_path_buf()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return Err(ExternalEditorError::InvalidEditor(editor.to_path_buf()));
        }
    }
    let mut child = std::process::Command::new(editor)
        .arg(image_path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|source| ExternalEditorError::Spawn {
            editor: editor.to_path_buf(),
            source,
        })?;
    let _ = std::thread::Builder::new()
        .name("rv-editor-reaper".to_owned())
        .spawn(move || {
            let _ = child.wait();
        });
    Ok(())
}
