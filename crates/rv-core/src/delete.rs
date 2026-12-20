// SPDX-License-Identifier: GPL-3.0-only
//! Delete-mode policy shared by the session dispatcher and UI confirmation flow.

use std::fmt;
use std::path::Path;

use crate::command::Effect;
use crate::settings::{AppConfig, DeleteMode};

/// Structured error returned by a platform delete operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteFileError {
    /// The target location cannot move files to the Recycle Bin / Trash (for example,
    /// removable media, a network share, or a disabled Recycle Bin).
    TrashUnsupported { reason: String },
    /// Any other failure such as permissions, a locked file, a missing path, or I/O damage.
    Io {
        kind: std::io::ErrorKind,
        message: String,
    },
}

impl fmt::Display for DeleteFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TrashUnsupported { reason } => write!(f, "Recycle Bin unavailable: {reason}"),
            Self::Io { message, .. } => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for DeleteFileError {}

/// Resolve the effective deletion mode for one request.
///
/// `permanent_override` (for example `Shift+Delete`) forces a one-off permanent deletion and
/// bypasses the configured Recycle Bin default.
pub fn effective_delete_mode(config_mode: DeleteMode, permanent_override: bool) -> DeleteMode {
    if permanent_override || config_mode == DeleteMode::Permanent {
        DeleteMode::Permanent
    } else {
        DeleteMode::RecycleBin
    }
}

/// Whether a deletion in `mode` must show a confirmation dialog first.
///
/// Permanent deletion always requires confirmation; Recycle Bin deletion requires it only when
/// `confirm_delete_to_trash` is enabled.
pub fn requires_delete_confirmation(mode: DeleteMode, confirm_delete_to_trash: bool) -> bool {
    match mode {
        DeleteMode::Permanent => true,
        DeleteMode::RecycleBin => confirm_delete_to_trash,
    }
}

/// Build the delete effect for the current image, or `None` when no image is displayed.
pub fn plan_delete_effect(
    current_path: Option<&Path>,
    config: &AppConfig,
    permanent_override: bool,
) -> Option<Effect> {
    let path = current_path?.to_path_buf();
    let mode = effective_delete_mode(config.delete_mode, permanent_override);
    Some(Effect::DeleteCurrent { path, mode })
}
