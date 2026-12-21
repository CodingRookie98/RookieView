// SPDX-License-Identifier: GPL-3.0-only
//! Pure delete-confirmation and result state machine shared by the shell and tests.

use std::path::{Path, PathBuf};

use rv_core::{
    AppConfig, DeleteFileError, DeleteMode, effective_delete_mode, requires_delete_confirmation,
};

use crate::ui_actions::{ShellUiState, UiModalKind};

/// Everything needed to delete one target and refill its list slot deterministically.
///
/// Captured when the delete request is first evaluated, before any confirmation dialog wait, so
/// background changes (for example an active slideshow) cannot invalidate the neighbor choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteTarget {
    pub path: PathBuf,
    pub mode: DeleteMode,
    /// Ordered image paths captured at request time.
    pub ordered_files: Vec<PathBuf>,
    /// Zero-based index of the requested image within `ordered_files`.
    pub current_index: usize,
    /// Directory to rescan when the deleted image was the last one.
    pub source_dir: PathBuf,
    /// Same-group companion paths detected when grouping is enabled; E-3 only lists them
    /// in the confirmation dialog and never deletes them implicitly.
    pub linked_companions: Vec<PathBuf>,
}

impl DeleteTarget {
    /// Build a standalone target for policy tests or single-path callers.
    pub fn detached(path: PathBuf, mode: DeleteMode) -> Self {
        let source_dir = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        let ordered_files = vec![path.clone()];
        Self {
            path,
            mode,
            ordered_files,
            current_index: 0,
            source_dir,
            linked_companions: Vec::new(),
        }
    }
}

/// File names of every same-group member involved in deleting `target` (primary first).
pub fn grouped_delete_file_names(target: &DeleteTarget) -> Vec<String> {
    let mut names = Vec::new();
    for path in std::iter::once(&target.path).chain(target.linked_companions.iter()) {
        let Some(name) = path.file_name() else {
            continue;
        };
        let name = name.to_string_lossy().into_owned();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// Dialog currently presented by `UiModalKind::DeleteConfirm`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteDialog {
    /// Confirmation before executing a deletion.
    Confirm {
        target: DeleteTarget,
        /// Whether the optional "Don't ask again" checkbox is checked.
        dont_ask_again: bool,
    },
    /// The target location cannot move the file to the Recycle Bin. The dialog itself is the
    /// confirmation for the one-step permanent-delete alternative.
    TrashUnsupported {
        target: DeleteTarget,
        reason: String,
    },
}

impl DeleteDialog {
    /// Captured deletion target this dialog applies to.
    pub fn target(&self) -> &DeleteTarget {
        match self {
            Self::Confirm { target, .. } | Self::TrashUnsupported { target, .. } => target,
        }
    }

    /// Image path this dialog applies to.
    pub fn path(&self) -> &Path {
        &self.target().path
    }

    /// Effective mode that the confirm button will execute.
    pub fn mode(&self) -> DeleteMode {
        match self {
            Self::Confirm { target, .. } => target.mode,
            Self::TrashUnsupported { .. } => DeleteMode::Permanent,
        }
    }

    /// Whether this dialog offers the optional "Don't ask again" checkbox.
    pub fn allows_dont_ask(&self) -> bool {
        matches!(
            self,
            Self::Confirm {
                target: DeleteTarget {
                    mode: DeleteMode::RecycleBin,
                    linked_companions,
                    ..
                },
                ..
            } if linked_companions.is_empty()
        )
    }

    /// Current checkbox state (always `false` when the checkbox is not offered).
    pub fn dont_ask_again(&self) -> bool {
        match self {
            Self::Confirm {
                target:
                    DeleteTarget {
                        mode: DeleteMode::RecycleBin,
                        linked_companions,
                        ..
                    },
                dont_ask_again,
            } if linked_companions.is_empty() => *dont_ask_again,
            _ => false,
        }
    }
}

/// Decision produced before executing a delete request or dialog confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeletePlan {
    /// Ignore the request (no current image, or a modal is already open).
    Ignore,
    /// Open a confirmation or `TrashUnsupported` dialog and wait for the user.
    Open(DeleteDialog),
    /// Execute the platform deletion immediately with the captured target.
    Execute(DeleteTarget),
}

/// Confirmed deletion returned after the user accepts a `DeleteConfirm` dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmedDelete {
    pub target: DeleteTarget,
    /// The user checked "Don't ask again" for Recycle Bin deletion; persist support disabled.
    pub disable_trash_confirmation: bool,
}

/// Classified result of one platform delete call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteOutcome {
    Success {
        path: PathBuf,
        mode: DeleteMode,
    },
    TrashUnsupported {
        path: PathBuf,
        reason: String,
    },
    Failed {
        path: PathBuf,
        mode: DeleteMode,
        message: String,
    },
}

/// Plan what to do for a `Command::DeleteCurrent` request using the current UI/config state.
///
/// The returned `DeleteTarget` is detached (single-path context); runtime callers should use
/// [`plan_delete_target`] with the captured session list snapshot instead.
pub fn plan_delete_command(
    ui: &ShellUiState,
    current_path: Option<&Path>,
    config: &AppConfig,
    permanent_override: bool,
) -> DeletePlan {
    plan_delete_command_with_links(ui, current_path, config, permanent_override, Vec::new())
}

/// Plan a delete request with same-group companion paths discovered by the runtime.
///
/// When `config.group_paired_files` is enabled and companions exist, confirmation is forced
/// even if `confirm_delete_to_trash` is disabled so companion files are never silently removed.
pub fn plan_delete_command_with_links(
    ui: &ShellUiState,
    current_path: Option<&Path>,
    config: &AppConfig,
    permanent_override: bool,
    linked_companions: Vec<PathBuf>,
) -> DeletePlan {
    if ui.active_modal != UiModalKind::None {
        return DeletePlan::Ignore;
    }
    let Some(path) = current_path else {
        return DeletePlan::Ignore;
    };
    let mode = effective_delete_mode(config.delete_mode, permanent_override);
    let mut target = DeleteTarget::detached(path.to_path_buf(), mode);
    if config.group_paired_files {
        target.linked_companions = linked_companions;
    }
    plan_delete_target(ui, target, config.confirm_delete_to_trash)
}

/// Plan what to do for a captured delete target and the current confirmation preference.
///
/// The mode is already resolved; this applies the confirmation policy and modal re-entry guard.
pub fn plan_delete_target(
    ui: &ShellUiState,
    target: DeleteTarget,
    confirm_delete_to_trash: bool,
) -> DeletePlan {
    if ui.active_modal != UiModalKind::None || target.path.as_os_str().is_empty() {
        return DeletePlan::Ignore;
    }
    let has_linked_companions = !target.linked_companions.is_empty();
    if has_linked_companions || requires_delete_confirmation(target.mode, confirm_delete_to_trash) {
        DeletePlan::Open(DeleteDialog::Confirm {
            target,
            dont_ask_again: false,
        })
    } else {
        DeletePlan::Execute(target)
    }
}

/// Toggle the "Don't ask again" checkbox for a Recycle Bin confirmation dialog.
///
/// Returns `true` when the active dialog supports the checkbox and the state changed.
pub fn toggle_dont_ask_again(ui: &mut ShellUiState) -> bool {
    if ui.active_modal != UiModalKind::DeleteConfirm {
        return false;
    }
    match ui.delete_dialog.as_mut() {
        Some(DeleteDialog::Confirm {
            target:
                DeleteTarget {
                    mode: DeleteMode::RecycleBin,
                    ..
                },
            dont_ask_again,
        }) => {
            *dont_ask_again = !*dont_ask_again;
            true
        }
        _ => false,
    }
}

/// Accept the active `DeleteConfirm` dialog and return the captured deletion to execute.
///
/// For `TrashUnsupported`, the dialog itself confirms the one-step permanent deletion requested
/// by the user, so no second nested confirmation is opened.
pub fn confirm_delete_dialog(ui: &mut ShellUiState) -> Option<ConfirmedDelete> {
    if ui.active_modal != UiModalKind::DeleteConfirm {
        return None;
    }
    let dialog = ui.delete_dialog.take()?;
    ui.active_modal = UiModalKind::None;
    match dialog {
        DeleteDialog::Confirm {
            target,
            dont_ask_again,
        } => {
            let disable_trash_confirmation =
                target.mode == DeleteMode::RecycleBin && dont_ask_again;
            Some(ConfirmedDelete {
                target,
                disable_trash_confirmation,
            })
        }
        DeleteDialog::TrashUnsupported { mut target, .. } => {
            target.mode = DeleteMode::Permanent;
            Some(ConfirmedDelete {
                target,
                disable_trash_confirmation: false,
            })
        }
    }
}

/// Cancel the active `DeleteConfirm` dialog without changing configuration.
pub fn cancel_delete_dialog(ui: &mut ShellUiState) -> bool {
    if ui.active_modal != UiModalKind::DeleteConfirm {
        return false;
    }
    ui.delete_dialog = None;
    ui.active_modal = UiModalKind::None;
    true
}

/// Activate `dialog` as the `DeleteConfirm` modal; returns `false` if another modal is open.
pub fn open_delete_dialog(ui: &mut ShellUiState, dialog: DeleteDialog) -> bool {
    if ui.active_modal != UiModalKind::None {
        return false;
    }
    ui.delete_dialog = Some(dialog);
    ui.active_modal = UiModalKind::DeleteConfirm;
    true
}

/// Open the D-05 `TrashUnsupported` choice dialog when no other modal is active.
pub fn open_trash_unsupported_dialog(
    ui: &mut ShellUiState,
    target: DeleteTarget,
    reason: String,
) -> bool {
    open_delete_dialog(ui, DeleteDialog::TrashUnsupported { target, reason })
}

/// Classify a platform delete callback result without ever converting it into another mode.
pub fn classify_delete_result(
    path: PathBuf,
    mode: DeleteMode,
    result: Result<(), DeleteFileError>,
) -> DeleteOutcome {
    match result {
        Ok(()) => DeleteOutcome::Success { path, mode },
        Err(DeleteFileError::TrashUnsupported { reason }) => {
            DeleteOutcome::TrashUnsupported { path, reason }
        }
        Err(DeleteFileError::Io { message, .. }) => DeleteOutcome::Failed {
            path,
            mode,
            message,
        },
    }
}
