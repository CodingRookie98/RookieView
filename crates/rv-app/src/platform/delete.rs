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
        trash::Error::Unknown { description } => {
            classify_freedesktop_unknown_description(&description)
        }
        #[cfg(all(
            unix,
            not(target_os = "macos"),
            not(target_os = "ios"),
            not(target_os = "android")
        ))]
        trash::Error::FileSystem { path, source } => {
            let is_source_permission = !is_trash_storage_path(&path);
            classify_freedesktop_fs_error(source.kind(), is_source_permission)
        }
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

#[cfg(all(
    unix,
    not(target_os = "macos"),
    not(target_os = "ios"),
    not(target_os = "android")
))]
fn is_trash_storage_path(path: &Path) -> bool {
    path.components().any(|component| {
        let seg = component.as_os_str().to_string_lossy();
        seg == "Trash" || seg.starts_with(".Trash")
    })
}

/// Classify a Linux/Freedesktop `trash::Error::Unknown` description into
/// [`DeleteFileError::TrashUnsupported`] vs ordinary [`DeleteFileError::Io`],
/// returning fixed sanitized English messages without echoing any file path.
pub fn classify_freedesktop_unknown_description(desc: &str) -> DeleteFileError {
    let lower = desc.to_ascii_lowercase();
    if lower.contains("xdg_data_home") || (lower.contains("home") && lower.contains("environment"))
    {
        return DeleteFileError::TrashUnsupported {
            reason: "the Trash location is unavailable because HOME/XDG_DATA_HOME is not set"
                .to_owned(),
        };
    }
    if lower.contains("mount table")
        || lower.contains("mount point")
        || lower.contains("/proc/mounts")
        || lower.contains("/etc/mtab")
        || lower.contains("mount")
    {
        return DeleteFileError::TrashUnsupported {
            reason: "the Trash is unavailable because mount points could not be determined"
                .to_owned(),
        };
    }
    if lower.contains("home trash")
        || lower.contains("trash dir")
        || lower.contains("valid trashes")
        || (lower.contains("trash")
            && (lower.contains("unavailable")
                || lower.contains("not found")
                || lower.contains("does not exist")
                || lower.contains("could not find")))
    {
        return DeleteFileError::TrashUnsupported {
            reason: "the system Trash directory is unavailable".to_owned(),
        };
    }
    DeleteFileError::Io {
        kind: io::ErrorKind::Other,
        message: "recycle operation failed".to_owned(),
    }
}

/// Classify a Linux/Freedesktop `trash::Error::FileSystem` error kind into
/// [`DeleteFileError::TrashUnsupported`] vs [`DeleteFileError::Io`], distinguishing
/// source-side `PermissionDenied` from Trash capability unavailability.
pub fn classify_freedesktop_fs_error(
    kind: io::ErrorKind,
    is_source_permission: bool,
) -> DeleteFileError {
    match kind {
        io::ErrorKind::ReadOnlyFilesystem => DeleteFileError::TrashUnsupported {
            reason: "the Trash is not available on a read-only filesystem".to_owned(),
        },
        io::ErrorKind::CrossesDevices => DeleteFileError::TrashUnsupported {
            reason: "the Trash cannot accept items across filesystems".to_owned(),
        },
        io::ErrorKind::PermissionDenied if !is_source_permission => {
            DeleteFileError::TrashUnsupported {
                reason: "the Trash directory is not writable or accessible".to_owned(),
            }
        }
        io::ErrorKind::PermissionDenied => DeleteFileError::Io {
            kind: io::ErrorKind::PermissionDenied,
            message: "permission denied".to_owned(),
        },
        io::ErrorKind::NotFound => DeleteFileError::Io {
            kind: io::ErrorKind::NotFound,
            message: "file not found".to_owned(),
        },
        other => DeleteFileError::Io {
            kind: other,
            message: "filesystem error during trash operation".to_owned(),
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

    #[test]
    fn freedesktop_classification_helpers_work_cross_platform_without_leaking_paths() {
        let missing_env = classify_freedesktop_unknown_description(
            "Neither the XDG_DATA_HOME nor the HOME environment variable was found",
        );
        assert!(matches!(
            missing_env,
            DeleteFileError::TrashUnsupported { .. }
        ));

        let mount_err = classify_freedesktop_unknown_description(
            "No mount points were found in \"/home/alice/secret_album\".",
        );
        assert!(matches!(
            mount_err,
            DeleteFileError::TrashUnsupported { .. }
        ));
        assert!(!mount_err.to_string().contains("secret_album"));

        let trash_unavail = classify_freedesktop_unknown_description(
            "trash dir unavailable at /mnt/nas/secret_path/.Trash-1000",
        );
        assert!(matches!(
            trash_unavail,
            DeleteFileError::TrashUnsupported { .. }
        ));
        assert!(!trash_unavail.to_string().contains("secret_path"));

        let generic_unknown =
            classify_freedesktop_unknown_description("unexpected backend failure /secret/file.png");
        assert!(matches!(
            generic_unknown,
            DeleteFileError::Io {
                kind: io::ErrorKind::Other,
                ..
            }
        ));
        assert!(!generic_unknown.to_string().contains("secret"));

        assert!(matches!(
            classify_freedesktop_fs_error(io::ErrorKind::ReadOnlyFilesystem, true),
            DeleteFileError::TrashUnsupported { .. }
        ));
        assert!(matches!(
            classify_freedesktop_fs_error(io::ErrorKind::CrossesDevices, true),
            DeleteFileError::TrashUnsupported { .. }
        ));
        assert!(matches!(
            classify_freedesktop_fs_error(io::ErrorKind::PermissionDenied, true),
            DeleteFileError::Io {
                kind: io::ErrorKind::PermissionDenied,
                ..
            }
        ));
        assert!(matches!(
            classify_freedesktop_fs_error(io::ErrorKind::PermissionDenied, false),
            DeleteFileError::TrashUnsupported { .. }
        ));
        assert!(matches!(
            classify_freedesktop_fs_error(io::ErrorKind::NotFound, true),
            DeleteFileError::Io {
                kind: io::ErrorKind::NotFound,
                ..
            }
        ));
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
        let source_perm = classify_trash_error(trash::Error::FileSystem {
            path: "/home/alice/secret_album/photo.png".into(),
            source: io::Error::from(io::ErrorKind::PermissionDenied),
        });
        assert!(
            matches!(
                source_perm,
                DeleteFileError::Io {
                    kind: io::ErrorKind::PermissionDenied,
                    ..
                }
            ),
            "{source_perm:?}"
        );
        assert!(!source_perm.to_string().contains("secret_album"));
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
