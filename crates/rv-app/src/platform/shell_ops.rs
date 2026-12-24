// SPDX-License-Identifier: GPL-3.0-only
//! OS shell launchers and non-overwriting file operations used by the viewer shell.

use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Error returned by [`move_file_without_overwrite`] and [`copy_file_exclusive`].
#[derive(Debug)]
pub enum MoveFileError {
    /// The destination directory already contains an entry with the same file name.
    TargetExists(PathBuf),
    /// An I/O operation failed while creating, moving, copying, or cleaning up files.
    Io {
        /// Path involved in the failed operation.
        path: PathBuf,
        /// Underlying I/O error.
        source: std::io::Error,
    },
}

impl fmt::Display for MoveFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TargetExists(path) => {
                write!(f, "destination file already exists: {}", path.display())
            }
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

impl std::error::Error for MoveFileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::TargetExists(_) => None,
            Self::Io { source, .. } => Some(source),
        }
    }
}

/// Move `src` into `dest_dir` without ever overwriting an existing destination entry.
///
/// Creates `dest_dir` when missing. Tries an atomic `std::fs::hard_link` into the destination
/// directory first, which fails with `AlreadyExists` instead of replacing an existing file.
/// Filesystems that reject hard links (cross-volume, FAT, etc.) fall back to
/// [`copy_file_exclusive`], which atomically creates the destination with `create_new`.
/// If removing the source fails after either path succeeds, the newly created destination is
/// rolled back so the source remains authoritative.
pub fn move_file_without_overwrite(src: &Path, dest_dir: &Path) -> Result<PathBuf, MoveFileError> {
    let file_name = src.file_name().ok_or_else(|| MoveFileError::Io {
        path: src.to_path_buf(),
        source: std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "source path has no file name",
        ),
    })?;
    std::fs::create_dir_all(dest_dir).map_err(|source| MoveFileError::Io {
        path: dest_dir.to_path_buf(),
        source,
    })?;
    let target = dest_dir.join(file_name);

    match std::fs::hard_link(src, &target) {
        Ok(()) => {
            if let Err(source) = std::fs::remove_file(src) {
                let _ = std::fs::remove_file(&target);
                return Err(MoveFileError::Io {
                    path: src.to_path_buf(),
                    source,
                });
            }
            Ok(target)
        }
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(MoveFileError::TargetExists(target))
        }
        Err(_) => {
            copy_file_exclusive(src, &target)?;
            if let Err(source) = remove_readonly_tolerant(src) {
                let _ = std::fs::remove_file(&target);
                return Err(MoveFileError::Io {
                    path: src.to_path_buf(),
                    source,
                });
            }
            Ok(target)
        }
    }
}

/// Copy `src` into `dest_dir`, creating `dest_dir` when missing, and return the copied path.
///
/// Existing destination files are overwritten, matching the shell's historical copy behavior.
pub fn copy_file_to_dir(src: &Path, dest_dir: &Path) -> std::io::Result<PathBuf> {
    let file_name = src.file_name().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "source path has no file name",
        )
    })?;
    std::fs::create_dir_all(dest_dir)?;
    let target = dest_dir.join(file_name);
    std::fs::copy(src, &target)?;
    Ok(target)
}

/// Copy `src` to a brand-new `target` using an atomic `create_new` open.
///
/// Returns [`MoveFileError::TargetExists`] when `target` already exists, leaving both files
/// untouched. Any I/O failure after `target` is created removes it before returning
/// [`MoveFileError::Io`]; `src` is never modified.
pub fn copy_file_exclusive(src: &Path, target: &Path) -> Result<(), MoveFileError> {
    let mut source = std::fs::File::open(src).map_err(|source| MoveFileError::Io {
        path: src.to_path_buf(),
        source,
    })?;
    let mut dest = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
        .map_err(|source| {
            if source.kind() == std::io::ErrorKind::AlreadyExists {
                MoveFileError::TargetExists(target.to_path_buf())
            } else {
                MoveFileError::Io {
                    path: target.to_path_buf(),
                    source,
                }
            }
        })?;
    let result = std::io::copy(&mut source, &mut dest)
        .and_then(|_| dest.flush())
        .and_then(|_| dest.sync_all());
    if let Err(source) = result {
        // Close the destination handle first so Windows can unlink the partial file.
        drop(dest);
        let _ = std::fs::remove_file(target);
        return Err(MoveFileError::Io {
            path: target.to_path_buf(),
            source,
        });
    }
    if let Ok(metadata) = source.metadata()
        && let Err(source) = std::fs::set_permissions(target, metadata.permissions())
    {
        drop(dest);
        let _ = std::fs::remove_file(target);
        return Err(MoveFileError::Io {
            path: target.to_path_buf(),
            source,
        });
    }
    Ok(())
}

/// Removes `path` after a copy; clears a read-only attribute if Windows denies deletion.
pub fn remove_readonly_tolerant(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
            let metadata = std::fs::metadata(path)?;
            if metadata.permissions().readonly() {
                make_writable(path)?;
                return std::fs::remove_file(path);
            }
            Err(err)
        }
        other => other,
    }
}

#[cfg_attr(
    windows,
    expect(
        clippy::permissions_set_readonly_false,
        reason = "Windows read-only attribute removal is needed before deleting a moved read-only source"
    )
)]
fn make_writable(path: &Path) -> std::io::Result<()> {
    let metadata = std::fs::metadata(path)?;
    let mut permissions = metadata.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = permissions.mode();
        permissions.set_mode(mode | 0o200);
    }
    #[cfg(windows)]
    {
        permissions.set_readonly(false);
    }
    std::fs::set_permissions(path, permissions)
}

/// Find the next or previous sibling directory of `current_file`'s directory that contains
/// at least one supported image, in natural name order.
pub fn find_sibling_image_folder(current_file: &Path, next: bool) -> Option<PathBuf> {
    let cur_dir = current_file.parent()?;
    let grandparent = cur_dir.parent()?;
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(grandparent)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .collect();
    dirs.sort_by(|a, b| {
        let an = a
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let bn = b
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        rv_core::natural_cmp(&an, &bn).then_with(|| a.cmp(b))
    });
    let cur_pos = dirs.iter().position(|d| d == cur_dir)?;
    let step: isize = if next { 1 } else { -1 };
    let mut idx = cur_pos as isize + step;
    while idx >= 0 && (idx as usize) < dirs.len() {
        let candidate = &dirs[idx as usize];
        if rv_core::collect_images(candidate)
            .map(|v| !v.is_empty())
            .unwrap_or(false)
        {
            return Some(candidate.clone());
        }
        idx += step;
    }
    None
}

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
