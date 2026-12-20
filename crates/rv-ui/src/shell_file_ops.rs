// SPDX-License-Identifier: GPL-3.0-only
//! File move/copy helpers extracted from `shell_actions.rs`.

use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Error returned by [`move_file_without_overwrite`].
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

/// Pick the post-move selection from the pre-move ordered list.
///
/// `files` and `current_index` come from the session snapshot before the move, so the order
/// already reflects the active sort order (for example `NameDesc` or `TakenDesc`). The moved
/// path is removed and the slot at `current_index` (clamped to the remaining length) selects
/// the adjacent image. Returns `None` when no image remains.
pub(crate) fn neighbor_after_move(
    files: &[PathBuf],
    current_index: usize,
    moved: &Path,
) -> Option<PathBuf> {
    let remaining: Vec<PathBuf> = files
        .iter()
        .filter(|path| path.as_path() != moved)
        .cloned()
        .collect();
    if remaining.is_empty() {
        return None;
    }
    let next_index = current_index.min(remaining.len() - 1);
    remaining.get(next_index).cloned()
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

/// Copy `src` to a brand-new `target` using an atomic `create_new` open.
///
/// Returns [`MoveFileError::TargetExists`] when `target` already exists, leaving both files
/// untouched. Any I/O failure after `target` is created removes it before returning
/// [`MoveFileError::Io`]; `src` is never modified.
pub(crate) fn copy_file_exclusive(src: &Path, target: &Path) -> Result<(), MoveFileError> {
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
fn remove_readonly_tolerant(path: &Path) -> std::io::Result<()> {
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

#[cfg(test)]
mod copy_permission_tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "rv-copy-exclusive-{label}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn copy_file_exclusive_preserves_read_only_attribute_and_contents() {
        let dir = temp_dir("readonly");
        let src = dir.join("src.bin");
        let target = dir.join("dest.bin");
        std::fs::write(&src, b"payload").expect("write src");
        let mut permissions = std::fs::metadata(&src).expect("meta").permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&src, permissions).expect("set readonly");

        copy_file_exclusive(&src, &target).expect("copy");
        assert_eq!(std::fs::read(&target).expect("read target"), b"payload");
        assert!(
            std::fs::metadata(&target)
                .expect("target meta")
                .permissions()
                .readonly(),
            "copied file must retain the source read-only attribute"
        );

        let _ = make_writable(&target);
        let _ = make_writable(&src);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn copy_file_exclusive_keeps_writable_source_writable() {
        let dir = temp_dir("writable");
        let src = dir.join("src.bin");
        let target = dir.join("dest.bin");
        std::fs::write(&src, b"payload").expect("write src");
        let _ = make_writable(&src);

        copy_file_exclusive(&src, &target).expect("copy");
        assert!(
            !std::fs::metadata(&target)
                .expect("target meta")
                .permissions()
                .readonly(),
            "copied file must stay writable when the source is writable"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos());
            let path = std::env::temp_dir().join(format!(
                "rookieview-shell-actions-{label}-{}-{id}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn neighbor_after_move_uses_sorted_order_and_clamps_index() {
        let c = PathBuf::from("c.png");
        let b = PathBuf::from("b.png");
        let a = PathBuf::from("a.png");
        let name_desc = vec![c.clone(), b.clone(), a.clone()];
        assert_eq!(neighbor_after_move(&name_desc, 0, &c), Some(b.clone()));
        assert_eq!(neighbor_after_move(&name_desc, 2, &a), Some(b.clone()));
        assert_eq!(neighbor_after_move(&name_desc, 99, &b), Some(a));
        assert_eq!(neighbor_after_move(std::slice::from_ref(&c), 0, &c), None);
        assert_eq!(neighbor_after_move(&[], 0, &c), None);
    }

    #[test]
    fn neighbor_after_move_returns_successor_when_current_is_not_moved() {
        let files = vec![
            PathBuf::from("a.png"),
            PathBuf::from("b.png"),
            PathBuf::from("c.png"),
        ];
        assert_eq!(
            neighbor_after_move(&files, 1, Path::new("other.png")),
            Some(PathBuf::from("b.png"))
        );
    }

    #[test]
    fn neighbor_after_move_handles_dual_primary_and_last_image_empty_fallback() {
        let a = PathBuf::from("a.png");
        let b = PathBuf::from("b.png");
        let c = PathBuf::from("c.png");
        let d = PathBuf::from("d.png");
        // Dual spread [a, b]: deleting primary a refills from b, without skipping it.
        let files = vec![a.clone(), b.clone(), c, d];
        assert_eq!(neighbor_after_move(&files, 0, &a), Some(b.clone()));
        // After the final remaining image is deleted there is no neighbor; the shell rescans
        // the folder and lands on the empty screen instead.
        assert_eq!(neighbor_after_move(std::slice::from_ref(&a), 0, &a), None);
        assert_eq!(neighbor_after_move(std::slice::from_ref(&b), 99, &b), None);
    }

    #[test]
    fn neighbor_after_move_uses_request_time_index_not_a_later_slideshow_index() {
        let a = PathBuf::from("a.png");
        let b = PathBuf::from("b.png");
        let c = PathBuf::from("c.png");
        let requested = vec![a.clone(), b.clone(), c.clone()];
        assert_eq!(neighbor_after_move(&requested, 0, &a), Some(b));
        // Re-reading the index after a slideshow advanced to b would skip b and select c.
        assert_eq!(neighbor_after_move(&requested, 1, &a), Some(c));
    }

    #[test]
    fn copy_file_exclusive_creates_new_target_and_preserves_source() {
        let dir = TempDir::new("copy-ok");
        let src = dir.path().join("src.png");
        let target = dir.path().join("target.png");
        fs::write(&src, b"payload").expect("write src");
        copy_file_exclusive(&src, &target).expect("exclusive copy should succeed");
        assert_eq!(fs::read(&src).expect("read src"), b"payload");
        assert_eq!(fs::read(&target).expect("read target"), b"payload");
    }

    #[test]
    fn copy_file_exclusive_refuses_existing_target_without_overwrite() {
        let dir = TempDir::new("copy-exists");
        let src = dir.path().join("src.png");
        let target = dir.path().join("target.png");
        fs::write(&src, b"source-payload").expect("write src");
        fs::write(&target, b"existing-payload").expect("write target");
        let err = copy_file_exclusive(&src, &target).expect_err("existing target must be refused");
        assert!(
            matches!(err, MoveFileError::TargetExists(ref path) if path == &target),
            "unexpected error: {err:?}"
        );
        assert_eq!(fs::read(&src).expect("read src"), b"source-payload");
        assert_eq!(fs::read(&target).expect("read target"), b"existing-payload");
    }

    #[test]
    fn copy_file_exclusive_missing_source_does_not_create_target() {
        let dir = TempDir::new("copy-missing");
        let src = dir.path().join("missing.png");
        let target = dir.path().join("target.png");
        let err = copy_file_exclusive(&src, &target).expect_err("missing source must fail");
        assert!(
            matches!(err, MoveFileError::Io { .. }),
            "unexpected error: {err:?}"
        );
        assert!(!target.exists(), "failed copy must not leave a target file");
    }
}
