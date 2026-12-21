// SPDX-License-Identifier: GPL-3.0-only
//! Delete request confirmation, pre-delete handle release, and post-delete navigation.

use std::path::{Path, PathBuf};

use gpui::{Context, Window};
use rv_core::{Command, DeleteFileError, DeleteMode};

use super::ViewerShell;
use super::shell_effects::redact_path_for_log;
use crate::delete_flow::{
    DeleteDialog, DeleteOutcome, DeletePlan, DeleteTarget, cancel_delete_dialog,
    classify_delete_result, confirm_delete_dialog, open_delete_dialog,
    open_trash_unsupported_dialog, plan_delete_target, toggle_dont_ask_again,
};
use crate::dialogs::group_labels::{linked_companions_for_path, scan_paired_candidates};

impl ViewerShell {
    /// Apply `Effect::DeleteCurrent { path, mode }` by opening the confirmation dialog or
    /// executing immediately when confirmation is disabled for Recycle Bin deletion.
    pub(super) fn handle_delete_effect(
        &mut self,
        path: PathBuf,
        mode: DeleteMode,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let target = self.capture_delete_target(&path, mode);
        let plan = plan_delete_target(
            &self.ui_state,
            target,
            self.session.config().confirm_delete_to_trash,
        );
        match plan {
            DeletePlan::Ignore => {}
            DeletePlan::Open(dialog) => self.present_delete_dialog(dialog, cx),
            DeletePlan::Execute(target) => self.execute_delete(target, window, cx),
        }
    }

    /// Snapshot the ordered list and target index at request time, before any modal wait.
    fn capture_delete_target(&self, path: &Path, mode: DeleteMode) -> DeleteTarget {
        let snap = self.session.snapshot();
        let ordered_files = snap.files.to_vec();
        let current_index = ordered_files
            .iter()
            .position(|candidate| candidate == path)
            .or(snap.current_index)
            .unwrap_or(0);
        let source_dir = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        let linked_companions = if self.session.config().group_paired_files {
            let candidates = scan_paired_candidates(&ordered_files);
            linked_companions_for_path(&candidates, path)
        } else {
            Vec::new()
        };
        DeleteTarget {
            path: path.to_path_buf(),
            mode,
            ordered_files,
            current_index,
            source_dir,
            linked_companions,
        }
    }

    /// Stop any active slideshow timer so the displayed image and list cannot advance while the
    /// confirmation dialog is open or a delete attempt is in progress.
    fn stop_slideshow_for_delete(&mut self) {
        let _ = self.session.dispatch(Command::SlideshowStop);
        self.slideshow_tick_task = None;
    }

    fn present_delete_dialog(&mut self, dialog: DeleteDialog, cx: &mut Context<Self>) {
        if !open_delete_dialog(&mut self.ui_state, dialog) {
            return;
        }
        self.stop_slideshow_for_delete();
        self.ui_state.active_top_panel = None;
        let _ = self.session.dispatch(Command::CloseOverlays);
        cx.notify();
    }

    /// Accept the active delete dialog. `TrashUnsupported` confirms the one-step permanent
    /// alternative directly without a nested second dialog.
    pub(super) fn confirm_delete_ui(
        &mut self,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(confirmed) = confirm_delete_dialog(&mut self.ui_state) else {
            return;
        };
        if confirmed.disable_trash_confirmation {
            let effects = self
                .session
                .dispatch(Command::SetConfirmDeleteToTrash(false));
            self.apply_effects_opt(effects, window.as_deref_mut(), cx);
        }
        self.execute_delete(confirmed.target, window, cx);
        cx.notify();
    }

    pub(super) fn toggle_delete_dont_ask_ui(&mut self, cx: &mut Context<Self>) {
        if toggle_dont_ask_again(&mut self.ui_state) {
            cx.notify();
        }
    }

    pub(super) fn cancel_delete_ui(&mut self, cx: &mut Context<Self>) {
        if cancel_delete_dialog(&mut self.ui_state) {
            cx.notify();
        }
    }

    fn execute_delete(
        &mut self,
        target: DeleteTarget,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let DeleteTarget {
            path,
            mode,
            ordered_files,
            current_index,
            source_dir,
            linked_companions,
        } = target;

        self.prepare_for_delete(&path, cx);

        let outcome = match &self.delete_file {
            Some(delete_file) => {
                classify_delete_result(path.clone(), mode, delete_file(&path, mode))
            }
            None => classify_delete_result(
                path.clone(),
                mode,
                Err(DeleteFileError::Io {
                    kind: std::io::ErrorKind::Unsupported,
                    message: "delete service unavailable".to_owned(),
                }),
            ),
        };
        let redacted = redact_path_for_log(&path, self.debug_log);
        match &outcome {
            DeleteOutcome::Success { .. } => {
                log::info!("delete succeeded path={redacted} mode={mode:?}");
            }
            DeleteOutcome::TrashUnsupported { .. } => {
                log::warn!("delete failed path={redacted} mode={mode:?}: recycle bin unsupported");
            }
            DeleteOutcome::Failed { message, .. } => {
                log::warn!("delete failed path={redacted} mode={mode:?}: {message}");
            }
        }

        match outcome {
            DeleteOutcome::Success {
                path: deleted_path,
                mode,
            } => {
                self.refresh_after_move(
                    &source_dir,
                    &ordered_files,
                    current_index,
                    &deleted_path,
                    window,
                    cx,
                );
                let msg = self.translator.t(match mode {
                    DeleteMode::RecycleBin => "delete-moved-to-trash-toast",
                    DeleteMode::Permanent => "delete-permanently-toast",
                });
                self.show_ui_toast(msg, cx);
            }
            DeleteOutcome::TrashUnsupported { reason, .. } => {
                let rejected_target = DeleteTarget {
                    path,
                    mode,
                    ordered_files,
                    current_index,
                    source_dir,
                    linked_companions,
                };
                if !open_trash_unsupported_dialog(
                    &mut self.ui_state,
                    rejected_target,
                    reason.clone(),
                ) {
                    let msg = self.translator.t_args(
                        "delete-failed-toast",
                        &[("error", fluent_bundle::FluentValue::from(reason))],
                    );
                    self.show_ui_toast(msg, cx);
                } else {
                    cx.notify();
                }
            }
            DeleteOutcome::Failed { message, .. } => {
                let msg = self.translator.t_args(
                    "delete-failed-toast",
                    &[("error", fluent_bundle::FluentValue::from(message))],
                );
                self.show_ui_toast(msg, cx);
            }
        }
    }

    /// Stop timers and release presenter/prefetch references before deletion.
    fn prepare_for_delete(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.stop_slideshow_for_delete();
        self.clear_animation_state();
        if let Some(id) = self.last_primary_id.take() {
            self.presenter.evict_image(id);
        }
        if let Some(id) = self.last_secondary_id.take() {
            self.presenter.evict_image(id);
        }
        self.last_render_key = None;
        if let Some(pool) = &self.prefetch_pool {
            self.prefetch_generation = self.prefetch_generation.wrapping_add(1);
            pool.cancel_older_than(self.prefetch_generation);
            let _ = pool.take_if_ready(path);
        }
        self.prefetched = None;
        cx.notify();
    }
}
