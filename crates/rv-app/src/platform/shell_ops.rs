// SPDX-License-Identifier: GPL-3.0-only
//! OS shell launchers and non-overwriting file operations used by the viewer shell.

use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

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

// ---------------------------------------------------------------------------
// v0.4.0 T-2: no-clobber rename and direct external-editor launch.
// ---------------------------------------------------------------------------

/// Error returned by [`rename_file`].
#[derive(Debug)]
pub enum RenameFileError {
    /// The requested name failed [`rv_core::validate_rename_filename`].
    InvalidName(rv_core::RenameFilenameError),
    /// A distinct entry already exists at the target path.
    TargetExists(PathBuf),
    /// The filesystem rename failed.
    Io {
        /// Path involved in the failed rename.
        path: PathBuf,
        /// Underlying I/O error.
        source: std::io::Error,
    },
}

impl fmt::Display for RenameFileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName(error) => write!(formatter, "invalid target file name: {error}"),
            Self::TargetExists(path) => {
                write!(
                    formatter,
                    "destination file already exists: {}",
                    path.display()
                )
            }
            Self::Io { path, source } => {
                write!(formatter, "rename {} failed: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for RenameFileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidName(error) => Some(error),
            Self::TargetExists(_) => None,
            Self::Io { source, .. } => Some(source),
        }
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

static NEXT_RENAME_STAGING_ID: AtomicU64 = AtomicU64::new(0);
const MAX_RENAME_STAGING_ATTEMPTS: usize = 8;

/// Rename `src` to a validated bare `new_name` inside the same parent directory.
///
/// The target can never escape `src`'s parent because `new_name` is validated with
/// [`rv_core::validate_rename_filename`] (no separators, traversal entries, reserved device
/// names, illegal/trailing characters). Existing distinct targets are refused without
/// modifying either file; on case-insensitive filesystems a case-only rename of `src` itself
/// (for example `photo.jpg` -> `Photo.JPG`) is permitted.
///
/// On Windows the no-clobber move uses `MoveFileExW` without `MOVEFILE_REPLACE_EXISTING`;
/// on Linux it uses `renameat2(RENAME_NOREPLACE)` with a hard-link fallback. Both fail
/// atomically with [`RenameFileError::TargetExists`] if another entry appears at the target.
pub fn rename_file(src: &Path, new_name: &str) -> Result<PathBuf, RenameFileError> {
    rv_core::validate_rename_filename(new_name).map_err(RenameFileError::InvalidName)?;
    let Some(src_name) = src.file_name() else {
        return Err(RenameFileError::Io {
            path: src.to_path_buf(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "source path has no file name",
            ),
        });
    };
    let parent = src.parent().ok_or_else(|| RenameFileError::Io {
        path: src.to_path_buf(),
        source: std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "source path has no parent directory",
        ),
    })?;
    let target = parent.join(new_name);
    if target == src {
        return match std::fs::symlink_metadata(src) {
            Ok(_) => Ok(target),
            Err(source) => Err(RenameFileError::Io {
                path: src.to_path_buf(),
                source,
            }),
        };
    }

    if target.exists() {
        let same_file = paths_refer_to_same_file(src, &target);
        if !same_file {
            return Err(RenameFileError::TargetExists(target));
        }
        if src_name == target.file_name().unwrap_or_default() {
            return Ok(target);
        }
        return rename_same_file_case_only(src, &target).map(|()| target);
    }
    rename_no_clobber(src, &target).map(|()| target)
}

fn paths_refer_to_same_file(left: &Path, right: &Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        // A symlink at the target path is a distinct directory entry even if it resolves to
        // the source; only a case-insensitive alias of the same regular file is allowed.
        let Ok(target_meta) = std::fs::symlink_metadata(right) else {
            return false;
        };
        if target_meta.file_type().is_symlink() {
            return false;
        }
        match (std::fs::canonicalize(left), std::fs::canonicalize(right)) {
            (Ok(left_canonical), Ok(right_canonical)) => left_canonical == right_canonical,
            _ => false,
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        // Case-sensitive filesystems never alias a different-cased target to the source;
        // any existing target is a distinct directory entry and must be refused.
        let _ = (left, right);
        false
    }
}

fn random_staging_token() -> [u8; 16] {
    use ring::rand::SecureRandom;

    let mut bytes = [0u8; 16];
    let rng = ring::rand::SystemRandom::new();
    if rng.fill(&mut bytes).is_ok() {
        return bytes;
    }
    fallback_staging_token()
}

fn fallback_staging_token() -> [u8; 16] {
    use std::collections::hash_map::RandomState;
    use std::hash::BuildHasher;
    use std::time::{SystemTime, UNIX_EPOCH};

    let counter = NEXT_RENAME_STAGING_ID.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0u128, |duration| duration.as_nanos());
    let hi = RandomState::new().hash_one((0x5256_5f52_454e_u64, pid, counter, nanos));
    let lo = RandomState::new().hash_one((0x5f54_4f4b_454e_u64, counter, pid, nanos));
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&hi.to_le_bytes());
    bytes[8..].copy_from_slice(&lo.to_le_bytes());
    bytes
}

fn format_hex_128(bytes: [u8; 16]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(32);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn sibling_staging_path(target: &Path) -> PathBuf {
    let parent = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let token = format_hex_128(random_staging_token());
    parent.join(format!(".rv-rename-{token}.tmp"))
}

fn rename_via_staging_with<G, F>(
    src: &Path,
    target: &Path,
    mut make_staging: G,
    mut rename_op: F,
) -> Result<(), RenameFileError>
where
    G: FnMut(&Path) -> PathBuf,
    F: FnMut(&Path, &Path) -> Result<(), RenameFileError>,
{
    let mut last_collision: Option<PathBuf> = None;
    let mut staged_path: Option<PathBuf> = None;

    for _ in 0..MAX_RENAME_STAGING_ATTEMPTS {
        let candidate = make_staging(target);
        match rename_op(src, &candidate) {
            Ok(()) => {
                staged_path = Some(candidate);
                break;
            }
            Err(RenameFileError::TargetExists(path)) => {
                last_collision = Some(path);
            }
            Err(err) => return Err(err),
        }
    }

    let Some(staging) = staged_path else {
        return Err(RenameFileError::Io {
            path: last_collision.unwrap_or_else(|| target.to_path_buf()),
            source: std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "failed to allocate a unique staging path for case-only rename",
            ),
        });
    };

    if let Err(err) = rename_op(&staging, target) {
        // Safe no-clobber rollback: restore src only if nothing raced into src.
        if let Err(rollback_err) = rename_op(&staging, src) {
            log::error!(
                "case-only rename failed ({err}) and rollback from staging {} to {} failed ({rollback_err})",
                staging.display(),
                src.display()
            );
            return Err(RenameFileError::Io {
                path: staging.clone(),
                source: std::io::Error::other(format!(
                    "rename failed ({err}); rollback to {} also failed ({rollback_err}); original file remains at {}",
                    src.display(),
                    staging.display()
                )),
            });
        }
        return Err(err);
    }
    Ok(())
}

fn rename_same_file_case_only(src: &Path, target: &Path) -> Result<(), RenameFileError> {
    match rename_no_clobber(src, target) {
        Ok(()) => Ok(()),
        Err(RenameFileError::Io { path, source })
            if matches!(
                source.kind(),
                std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::NotFound
            ) =>
        {
            Err(RenameFileError::Io { path, source })
        }
        // Fall back to a two-step no-clobber rename through an unpredictable sibling staging
        // name for filesystems that reject a direct case-only rename of the same file.
        Err(_) => rename_via_staging_with(src, target, sibling_staging_path, rename_no_clobber),
    }
}

#[cfg(target_os = "windows")]
fn rename_no_clobber(src: &Path, target: &Path) -> Result<(), RenameFileError> {
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};

    const ERROR_FILE_EXISTS: i32 = 80;
    const ERROR_ALREADY_EXISTS: i32 = 183;

    let wide = |path: &Path| -> Vec<u16> {
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    };
    let src_wide = wide(src);
    let target_wide = wide(target);
    // SAFETY: both paths are NUL-terminated UTF-16 buffers alive across the call, and the
    // flags intentionally omit MOVEFILE_REPLACE_EXISTING so an existing target is never
    // overwritten (any racing creation fails atomically with an already-exists error).
    let ok = unsafe {
        MoveFileExW(
            src_wide.as_ptr(),
            target_wide.as_ptr(),
            MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok != 0 {
        return Ok(());
    }
    let err = std::io::Error::last_os_error();
    if matches!(
        err.raw_os_error(),
        Some(ERROR_FILE_EXISTS | ERROR_ALREADY_EXISTS)
    ) {
        Err(RenameFileError::TargetExists(target.to_path_buf()))
    } else {
        Err(RenameFileError::Io {
            path: src.to_path_buf(),
            source: err,
        })
    }
}

#[cfg(target_os = "linux")]
fn rename_no_clobber(src: &Path, target: &Path) -> Result<(), RenameFileError> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    const AT_FDCWD: i32 = -100;
    const RENAME_NOREPLACE: u32 = 1;
    const EEXIST: i32 = 17;
    const EINVAL: i32 = 22;
    const ENOSYS: i32 = 38;

    unsafe extern "C" {
        fn renameat2(
            olddirfd: i32,
            oldpath: *const std::ffi::c_char,
            newdirfd: i32,
            newpath: *const std::ffi::c_char,
            flags: u32,
        ) -> i32;
    }

    let to_c_string = |path: &Path| {
        CString::new(path.as_os_str().as_bytes()).map_err(|_| RenameFileError::Io {
            path: path.to_path_buf(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "path contains a NUL byte",
            ),
        })
    };
    let src_c = to_c_string(src)?;
    let target_c = to_c_string(target)?;
    // SAFETY: both C strings are valid NUL-terminated paths alive across the call and
    // AT_FDCWD resolves relative paths without extra directory handles.
    let result = unsafe {
        renameat2(
            AT_FDCWD,
            src_c.as_ptr(),
            AT_FDCWD,
            target_c.as_ptr(),
            RENAME_NOREPLACE,
        )
    };
    if result == 0 {
        return Ok(());
    }
    let err = std::io::Error::last_os_error();
    match err.raw_os_error() {
        Some(EEXIST) => Err(RenameFileError::TargetExists(target.to_path_buf())),
        Some(EINVAL | ENOSYS) => rename_no_clobber_fallback(src, target),
        _ => Err(RenameFileError::Io {
            path: src.to_path_buf(),
            source: err,
        }),
    }
}

#[cfg(unix)]
fn rename_no_clobber_fallback(src: &Path, target: &Path) -> Result<(), RenameFileError> {
    // Hard-link creation is atomic and fails with AlreadyExists instead of replacing target.
    match std::fs::hard_link(src, target) {
        Ok(()) => {
            if let Err(source) = std::fs::remove_file(src) {
                let _ = std::fs::remove_file(target);
                return Err(RenameFileError::Io {
                    path: src.to_path_buf(),
                    source,
                });
            }
            Ok(())
        }
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(RenameFileError::TargetExists(target.to_path_buf()))
        }
        Err(source) => Err(RenameFileError::Io {
            path: target.to_path_buf(),
            source,
        }),
    }
}

#[cfg(all(unix, not(target_os = "linux")))]
fn rename_no_clobber(src: &Path, target: &Path) -> Result<(), RenameFileError> {
    rename_no_clobber_fallback(src, target)
}

#[cfg(not(any(target_os = "windows", unix)))]
fn rename_no_clobber(src: &Path, target: &Path) -> Result<(), RenameFileError> {
    if target.exists() {
        return Err(RenameFileError::TargetExists(target.to_path_buf()));
    }
    std::fs::rename(src, target).map_err(|source| RenameFileError::Io {
        path: src.to_path_buf(),
        source,
    })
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct UnitTempDir {
        path: PathBuf,
    }

    impl UnitTempDir {
        fn new(label: &str) -> Self {
            let id = NEXT_RENAME_STAGING_ID.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let path = std::env::temp_dir().join(format!(
                "rookieview-shell-ops-unit-{label}-{}-{id}-{nanos}",
                std::process::id()
            ));
            if let Err(err) = fs::create_dir_all(&path) {
                panic!("create temp dir: {err}");
            }
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for UnitTempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn sibling_staging_path_uses_unpredictable_128_bit_hex_tokens() {
        let target = Path::new("album/SecretPhoto.JPG");
        let mut seen = HashSet::new();
        for _ in 0..32 {
            let staged = sibling_staging_path(target);
            assert_eq!(staged.parent(), Some(Path::new("album")));
            let Some(file_name) = staged.file_name().and_then(|n| n.to_str()) else {
                panic!("staging path missing UTF-8 file name: {staged:?}");
            };
            let Some(middle) = file_name
                .strip_prefix(".rv-rename-")
                .and_then(|s| s.strip_suffix(".tmp"))
            else {
                panic!("unexpected staging filename format: {file_name}");
            };
            assert_eq!(middle.len(), 32, "expected 128-bit hex token: {file_name}");
            assert!(
                middle
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
                "expected lowercase hex token: {file_name}"
            );
            assert!(!file_name.contains("SecretPhoto"), "{file_name}");
            assert!(
                seen.insert(file_name.to_owned()),
                "duplicate token: {file_name}"
            );
        }

        let bare = sibling_staging_path(Path::new("bare.png"));
        assert_eq!(bare.parent(), Some(Path::new(".")));
    }

    #[test]
    fn fallback_staging_token_produces_distinct_128_bit_values() {
        let mut seen = HashSet::new();
        for _ in 0..16 {
            let token = fallback_staging_token();
            assert!(seen.insert(token), "duplicate fallback token: {token:?}");
        }
    }

    #[test]
    fn rename_via_staging_retries_past_collisions_without_clobbering() {
        let dir = UnitTempDir::new("staging-retry");
        let src = dir.path().join("photo.jpg");
        let target = dir.path().join("Photo.JPG");
        if let Err(err) = fs::write(&src, b"original-image") {
            panic!("write src: {err}");
        }

        let c0 = dir.path().join(".rv-rename-collision-0.tmp");
        let c1 = dir.path().join(".rv-rename-collision-1.tmp");
        let c2 = dir.path().join(".rv-rename-collision-2.tmp");
        let free = dir.path().join(".rv-rename-free-3.tmp");
        for (idx, path) in [&c0, &c1, &c2].into_iter().enumerate() {
            if let Err(err) = fs::write(path, format!("existing-{idx}")) {
                panic!("write collider: {err}");
            }
        }

        let candidates = [c0.clone(), c1.clone(), c2.clone(), free.clone()];
        let mut attempt = 0usize;
        let result = rename_via_staging_with(
            &src,
            &target,
            |_| {
                let picked = candidates[attempt].clone();
                attempt += 1;
                picked
            },
            rename_no_clobber,
        );
        assert!(result.is_ok(), "expected retry success: {result:?}");
        assert_eq!(attempt, 4);
        assert!(!free.exists(), "staging file must be moved to target");
        assert_eq!(
            fs::read(&target).ok().as_deref(),
            Some(b"original-image".as_slice())
        );
        for (idx, path) in [&c0, &c1, &c2].into_iter().enumerate() {
            assert_eq!(
                fs::read_to_string(path).ok().as_deref(),
                Some(format!("existing-{idx}").as_str()),
                "pre-existing colliding staging file must not be clobbered"
            );
        }
    }

    #[test]
    fn rename_via_staging_aborts_after_bounded_collision_budget() {
        let dir = UnitTempDir::new("staging-budget");
        let src = dir.path().join("photo.jpg");
        let target = dir.path().join("Photo.JPG");
        if let Err(err) = fs::write(&src, b"original-image") {
            panic!("write src: {err}");
        }
        let mut colliders = Vec::new();
        for i in 0..MAX_RENAME_STAGING_ATTEMPTS {
            let path = dir.path().join(format!(".rv-rename-occupied-{i}.tmp"));
            if let Err(err) = fs::write(&path, format!("occupied-{i}")) {
                panic!("write collider: {err}");
            }
            colliders.push(path);
        }

        let mut attempt = 0usize;
        let result = rename_via_staging_with(
            &src,
            &target,
            |_| {
                let picked = colliders[attempt].clone();
                attempt += 1;
                picked
            },
            rename_no_clobber,
        );
        assert_eq!(attempt, MAX_RENAME_STAGING_ATTEMPTS);
        assert!(
            matches!(
                result,
                Err(RenameFileError::Io { ref source, .. })
                    if source.kind() == std::io::ErrorKind::AlreadyExists
            ),
            "unexpected exhaustion error: {result:?}"
        );
        assert_eq!(
            fs::read(&src).ok().as_deref(),
            Some(b"original-image".as_slice())
        );
        for (i, path) in colliders.iter().enumerate() {
            assert_eq!(
                fs::read_to_string(path).ok().as_deref(),
                Some(format!("occupied-{i}").as_str())
            );
        }
    }

    #[test]
    fn rename_via_staging_rolls_back_without_clobbering_on_step2_failure() {
        // Case A: step 2 fails while src is free -> staging rolls back cleanly to src.
        let dir = UnitTempDir::new("staging-rollback-clean");
        let src = dir.path().join("photo.jpg");
        let target = dir.path().join("occupied.jpg");
        if let Err(err) = fs::write(&src, b"source-data") {
            panic!("write src: {err}");
        }
        if let Err(err) = fs::write(&target, b"target-data") {
            panic!("write target: {err}");
        }
        let staging = dir.path().join(".rv-rename-rollback-a.tmp");
        let err = rename_via_staging_with(&src, &target, |_| staging.clone(), rename_no_clobber);
        assert!(
            matches!(err, Err(RenameFileError::TargetExists(ref p)) if p == &target),
            "expected TargetExists on step 2: {err:?}"
        );
        assert!(!staging.exists(), "staging must be rolled back to src");
        assert_eq!(
            fs::read(&src).ok().as_deref(),
            Some(b"source-data".as_slice())
        );
        assert_eq!(
            fs::read(&target).ok().as_deref(),
            Some(b"target-data".as_slice())
        );

        // Case B: a racing file appears at src before rollback -> rollback must not clobber it.
        let dir_b = UnitTempDir::new("staging-rollback-race");
        let src_b = dir_b.path().join("photo.jpg");
        let target_b = dir_b.path().join("occupied.jpg");
        let staging_b = dir_b.path().join(".rv-rename-rollback-b.tmp");
        if let Err(err) = fs::write(&src_b, b"source-b") {
            panic!("write src_b: {err}");
        }
        if let Err(err) = fs::write(&target_b, b"target-b") {
            panic!("write target_b: {err}");
        }
        let mut step = 0usize;
        let err_b = rename_via_staging_with(
            &src_b,
            &target_b,
            |_| staging_b.clone(),
            |from, to| {
                step += 1;
                let res = rename_no_clobber(from, to);
                if step == 1 && res.is_ok() {
                    // Simulate a racing process creating a new file at src_b before step 2.
                    if let Err(write_err) = fs::write(&src_b, b"raced-src") {
                        panic!("write raced src_b: {write_err}");
                    }
                }
                res
            },
        );
        assert!(
            matches!(err_b, Err(RenameFileError::Io { ref path, .. }) if path == &staging_b),
            "expected Io reporting stranded staging path on rollback failure: {err_b:?}"
        );
        let msg_b = err_b
            .as_ref()
            .err()
            .map_or_else(String::new, ToString::to_string);
        let staging_str = staging_b.display().to_string();
        let target_str = target_b.display().to_string();
        let src_str = src_b.display().to_string();
        assert!(
            msg_b.contains(&staging_str) && msg_b.contains(&target_str) && msg_b.contains(&src_str),
            "rollback error must surface staging, original target error, and src path: {msg_b}"
        );
        assert_eq!(
            fs::read(&src_b).ok().as_deref(),
            Some(b"raced-src".as_slice()),
            "rollback must never clobber a racing file at src"
        );
        assert_eq!(
            fs::read(&staging_b).ok().as_deref(),
            Some(b"source-b".as_slice()),
            "original file content remains preserved in staging when src is occupied"
        );
        assert_eq!(
            fs::read(&target_b).ok().as_deref(),
            Some(b"target-b".as_slice())
        );

        // Case C: non-TargetExists step-2 + rollback I/O failures preserve both messages and staging.
        let fake_src = dir_b.path().join("orig.png");
        let fake_dst = dir_b.path().join("DEST.PNG");
        let fake_stage = dir_b.path().join(".rv-rename-double-fail.tmp");
        let mut call_idx = 0usize;
        let err_c = rename_via_staging_with(
            &fake_src,
            &fake_dst,
            |_| fake_stage.clone(),
            |from, to| {
                call_idx += 1;
                match call_idx {
                    1 => Ok(()),
                    2 => Err(RenameFileError::Io {
                        path: to.to_path_buf(),
                        source: std::io::Error::new(
                            std::io::ErrorKind::PermissionDenied,
                            "step2-denied",
                        ),
                    }),
                    _ => Err(RenameFileError::Io {
                        path: from.to_path_buf(),
                        source: std::io::Error::other("rollback-locked"),
                    }),
                }
            },
        );
        let msg_c = err_c
            .as_ref()
            .err()
            .map_or_else(String::new, ToString::to_string);
        assert!(
            matches!(err_c, Err(RenameFileError::Io { ref path, .. }) if path == &fake_stage),
            "expected Io with stranded staging path: {err_c:?}"
        );
        assert!(
            msg_c.contains("step2-denied")
                && msg_c.contains("rollback-locked")
                && msg_c.contains(&fake_stage.display().to_string()),
            "missing diagnostic details in double-failure message: {msg_c}"
        );
    }
}
