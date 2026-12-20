// SPDX-License-Identifier: GPL-3.0-only
//! Platform deletion: move to the system Recycle Bin / Trash or delete permanently.

use std::io;
use std::path::Path;

use rv_core::{DeleteFileError, DeleteMode};

/// Windows `COPYENGINE_E_RECYCLE_*` HRESULTs reported when an item cannot be recycled.
const COPYENGINE_E_RECYCLE_UNKNOWN_ERROR: u32 = 0x8027_0035;
const COPYENGINE_E_RECYCLE_FORCE_NUKE: u32 = 0x8027_0036;
const COPYENGINE_E_RECYCLE_SIZE_TOO_BIG: u32 = 0x8027_0037;
const COPYENGINE_E_RECYCLE_PATH_TOO_LONG: u32 = 0x8027_0038;
const COPYENGINE_E_RECYCLE_BIN_NOT_FOUND: u32 = 0x8027_003a;

/// Delete `path` using `mode`.
///
/// Recycle Bin deletion never falls back to permanent deletion: if the system backend cannot
/// recycle the item, the error is surfaced as [`DeleteFileError::TrashUnsupported`] or
/// [`DeleteFileError::Io`] and the file is left in place.
pub fn delete_file(path: &Path, mode: DeleteMode) -> Result<(), DeleteFileError> {
    let metadata = std::fs::symlink_metadata(path).map_err(map_io)?;
    if !metadata.is_file() && !metadata.file_type().is_symlink() {
        return Err(DeleteFileError::Io {
            kind: io::ErrorKind::InvalidInput,
            message: "delete target is not a file".to_owned(),
        });
    }
    match mode {
        DeleteMode::Permanent => std::fs::remove_file(path).map_err(map_io),
        DeleteMode::RecycleBin => delete_to_trash_on_worker(path.to_path_buf()),
    }
}

/// Run `trash::delete` on a fresh thread so its COM apartment initialization cannot clash
/// with the UI thread's apartment model.
fn delete_to_trash_on_worker(path: std::path::PathBuf) -> Result<(), DeleteFileError> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let handle = std::thread::Builder::new()
        .name("rv-trash-delete".into())
        .spawn(move || {
            let result = trash::delete(&path).map_err(classify_trash_error);
            let _ = tx.send(result);
        })
        .map_err(map_io)?;
    let result = rx.recv().unwrap_or_else(|_| {
        Err(DeleteFileError::Io {
            kind: io::ErrorKind::Other,
            message: "delete worker terminated unexpectedly".to_owned(),
        })
    });
    let _ = handle.join();
    result
}

fn map_io(err: io::Error) -> DeleteFileError {
    DeleteFileError::Io {
        kind: err.kind(),
        message: err.to_string(),
    }
}

/// Classify an error from the `trash` backend into `TrashUnsupported` vs ordinary I/O failure.
pub fn classify_trash_error(err: trash::Error) -> DeleteFileError {
    match err {
        trash::Error::Os { code, .. } => {
            if let Some(reason) = recycle_unsupported_reason(code) {
                DeleteFileError::TrashUnsupported {
                    reason: reason.to_owned(),
                }
            } else {
                DeleteFileError::Io {
                    kind: io::ErrorKind::Other,
                    message: shell_error_message(code),
                }
            }
        }
        #[cfg(all(
            unix,
            not(target_os = "macos"),
            not(target_os = "ios"),
            not(target_os = "android")
        ))]
        trash::Error::FileSystem { source, .. } => match source.kind() {
            io::ErrorKind::PermissionDenied
            | io::ErrorKind::ReadOnlyFilesystem
            | io::ErrorKind::CrossesDevices => DeleteFileError::TrashUnsupported {
                reason: source.to_string(),
            },
            kind => DeleteFileError::Io {
                kind,
                message: source.to_string(),
            },
        },
        trash::Error::TargetedRoot => DeleteFileError::Io {
            kind: io::ErrorKind::InvalidInput,
            message: "cannot delete a root folder".to_owned(),
        },
        trash::Error::CouldNotAccess { .. } => DeleteFileError::Io {
            kind: io::ErrorKind::Other,
            message: "cannot access the target file".to_owned(),
        },
        trash::Error::CanonicalizePath { .. } => DeleteFileError::Io {
            kind: io::ErrorKind::NotFound,
            message: "cannot resolve the target path".to_owned(),
        },
        trash::Error::ConvertOsString { .. } => DeleteFileError::Io {
            kind: io::ErrorKind::InvalidInput,
            message: "invalid file name".to_owned(),
        },
        _ => DeleteFileError::Io {
            kind: io::ErrorKind::Other,
            message: "recycle operation failed".to_owned(),
        },
    }
}

fn recycle_unsupported_reason(code: i32) -> Option<&'static str> {
    match code as u32 {
        COPYENGINE_E_RECYCLE_UNKNOWN_ERROR => Some("the Recycle Bin operation failed"),
        COPYENGINE_E_RECYCLE_FORCE_NUKE => {
            Some("the Recycle Bin is not available on this location")
        }
        COPYENGINE_E_RECYCLE_SIZE_TOO_BIG => Some("the item is too large for the Recycle Bin"),
        COPYENGINE_E_RECYCLE_PATH_TOO_LONG => Some("the item path is too long for the Recycle Bin"),
        COPYENGINE_E_RECYCLE_BIN_NOT_FOUND => {
            Some("the Recycle Bin could not be found or is unavailable")
        }
        _ => None,
    }
}

/// Map a Windows shell HRESULT to a path-free diagnostic message.
pub fn shell_error_message(code: i32) -> String {
    match code as u32 {
        0x8027_0021 => "access denied".to_owned(),
        0x8027_0023 => "file not found".to_owned(),
        0x8027_0025 => "network location disconnected".to_owned(),
        0x8027_0027 => "file is in use by another process".to_owned(),
        0x8027_0032 | 0x8027_0033 => "not enough disk space".to_owned(),
        0x8027_003f => "file is read-only".to_owned(),
        0x8027_0048 | 0x8027_004a => "blocked by policy".to_owned(),
        0x8007_0002 => "file not found".to_owned(),
        0x8007_0005 => "access denied".to_owned(),
        0x8007_0020 => "file is in use by another process".to_owned(),
        0x8007_0021 => "file is locked".to_owned(),
        other => format!("Windows shell error 0x{other:08X}"),
    }
}

/// Whether a Windows shell HRESULT means the location cannot accept items in the Recycle Bin.
pub fn is_recycle_unsupported_code(code: i32) -> bool {
    recycle_unsupported_reason(code).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::env::temp_dir().join(format!(
            "rv-delete-{label}-{}-{nanos}.png",
            std::process::id()
        ))
    }

    #[test]
    fn recycle_specific_hresults_are_classified_as_trash_unsupported() {
        for code in [
            0x8027_0035_u32,
            0x8027_0036,
            0x8027_0037,
            0x8027_0038,
            0x8027_003a,
        ] {
            assert!(is_recycle_unsupported_code(code as i32), "{code:#x}");
            let mapped = classify_trash_error(trash::Error::Os {
                code: code as i32,
                description: "recycle unavailable".to_owned(),
            });
            assert!(
                matches!(mapped, DeleteFileError::TrashUnsupported { .. }),
                "{mapped:?}"
            );
        }
    }

    #[test]
    fn classified_messages_never_echo_paths_from_raw_shell_descriptions() {
        let secret = "C:\\SECRET_PRIVATE_ALBUM\\secret_photo.png";
        for code in [0x8027_0036_u32, 0x8027_0021] {
            let mapped = classify_trash_error(trash::Error::Os {
                code: code as i32,
                description: format!("windows error: {secret}: failure"),
            });
            let rendered = mapped.to_string();
            assert!(!rendered.contains("SECRET_PRIVATE_ALBUM"), "{rendered}");
            assert!(!rendered.contains("secret_photo"), "{rendered}");
        }
        let mapped = classify_trash_error(trash::Error::CouldNotAccess {
            target: secret.to_owned(),
        });
        assert!(!mapped.to_string().contains("SECRET_PRIVATE_ALBUM"));
    }

    #[test]
    fn ordinary_shell_and_access_errors_are_not_classified_as_trash_unsupported() {
        for code in [0x8027_0021_u32, 0x8027_0023, 0x8027_0027, 0x8007_0005] {
            assert!(!is_recycle_unsupported_code(code as i32), "{code:#x}");
            let mapped = classify_trash_error(trash::Error::Os {
                code: code as i32,
                description: "access denied".to_owned(),
            });
            assert!(matches!(mapped, DeleteFileError::Io { .. }), "{mapped:?}");
        }
        let mapped = classify_trash_error(trash::Error::CouldNotAccess {
            target: "missing.png".to_owned(),
        });
        assert!(matches!(mapped, DeleteFileError::Io { .. }));
    }

    #[cfg(all(
        unix,
        not(target_os = "macos"),
        not(target_os = "ios"),
        not(target_os = "android")
    ))]
    #[test]
    fn freedesktop_filesystem_failures_distinguish_unavailable_from_plain_io() {
        let unsupported = classify_trash_error(trash::Error::FileSystem {
            path: "photo.png".into(),
            source: io::Error::from(io::ErrorKind::ReadOnlyFilesystem),
        });
        assert!(
            matches!(unsupported, DeleteFileError::TrashUnsupported { .. }),
            "{unsupported:?}"
        );
        let io_err = classify_trash_error(trash::Error::FileSystem {
            path: "photo.png".into(),
            source: io::Error::from(io::ErrorKind::NotFound),
        });
        assert!(
            matches!(
                io_err,
                DeleteFileError::Io {
                    kind: io::ErrorKind::NotFound,
                    ..
                }
            ),
            "{io_err:?}"
        );
    }

    #[test]
    fn permanent_delete_removes_a_regular_file_without_using_the_recycle_bin() {
        let path = temp_path("permanent");
        fs::write(&path, b"temporary").expect("write temp file");
        delete_file(&path, DeleteMode::Permanent).expect("permanent delete");
        assert!(!path.exists());
    }

    #[test]
    fn permanent_delete_reports_io_errors_and_rejects_non_files() {
        let missing = temp_path("missing");
        let err = delete_file(&missing, DeleteMode::Permanent).expect_err("missing file");
        assert!(matches!(
            err,
            DeleteFileError::Io {
                kind: io::ErrorKind::NotFound,
                ..
            }
        ));

        let dir = std::env::temp_dir();
        let err = delete_file(&dir, DeleteMode::Permanent).expect_err("directory rejected");
        assert!(matches!(
            err,
            DeleteFileError::Io {
                kind: io::ErrorKind::InvalidInput,
                ..
            }
        ));
        assert!(
            dir.is_dir(),
            "directory must never be removed by file deletion"
        );
    }
}
