// SPDX-License-Identifier: GPL-3.0-only
//! No-clobber file renaming with 128-bit unpredictable staging for case-only renames.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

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
    let state = RandomState::new();
    let hi = state.hash_one((0x5256_5f52_454e_u64, pid, counter, nanos));
    let lo = state.hash_one((0x5f54_4f4b_454e_u64, hi, counter, pid, nanos));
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

#[cfg(test)]
#[path = "rename_tests.rs"]
mod tests;
