// SPDX-License-Identifier: GPL-3.0-only
//! Delete request confirmation, pre-delete handle release, and post-delete navigation.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{Context, Window};
use rv_core::{Command, DeleteMode, ViewerSession};

use super::shell_effects::{HostPlatform, NeighborPrefetcher, redact_path_for_log};
use super::{MediaJobTracker, RenderCoordinator, ViewerShell};
use crate::delete_flow::{
    DeleteDialog, DeleteOutcome, DeletePlan, DeleteTarget, cancel_delete_dialog,
    classify_delete_result, confirm_delete_dialog, open_delete_dialog,
    open_trash_unsupported_dialog, plan_delete_target, toggle_dont_ask_again,
};
use crate::dialogs::group_labels::companions_with_fallback_with_preference;
use crate::i18n::Translator;
use crate::ui_actions::ShellUiState;

struct DeleteSuccessFollowUp {
    source_dir: PathBuf,
    ordered_files: Vec<PathBuf>,
    current_index: usize,
    deleted_path: PathBuf,
    toast: String,
}

enum DeletePostAction {
    Success(DeleteSuccessFollowUp),
    Toast(String),
}

struct DeleteFollowUp {
    notify: bool,
    /// A delete-path `SlideshowStop` wrote a fresh `SlideshowStopped` OSD hint that must refresh
    /// the shared auto-dismiss deadline.
    refresh_osd: bool,
    /// Opening a delete confirmation dialog must also close any responsive overflow menus via
    /// `ViewerShell::close_overflow_menus` so the hover-bar grace timer stays in sync.
    close_overflow_menus: bool,
    post: Option<DeletePostAction>,
}

struct DeleteRuntime<'a> {
    session: &'a mut ViewerSession,
    ui_state: &'a mut ShellUiState,
    media_jobs: &'a mut MediaJobTracker,
    render: &'a mut RenderCoordinator,
    prefetch_pool: &'a Option<Arc<dyn NeighborPrefetcher>>,
    host: &'a Arc<dyn HostPlatform>,
    translator: &'a Translator,
    debug_log: bool,
}

impl DeleteRuntime<'_> {
    fn handle_delete_effect(&mut self, path: PathBuf, mode: DeleteMode) -> DeleteFollowUp {
        let target = self.capture_delete_target(&path, mode);
        let plan = plan_delete_target(
            self.ui_state,
            target,
            self.session.config().confirm_delete_to_trash,
        );
        match plan {
            DeletePlan::Ignore => DeleteFollowUp {
                notify: false,
                refresh_osd: false,
                close_overflow_menus: false,
                post: None,
            },
            DeletePlan::Open(dialog) => self.present_delete_dialog(dialog),
            DeletePlan::Execute(target) => self.execute_delete(target),
        }
    }

    /// Snapshot the ordered list and target index at request time, before any modal wait.
    fn capture_delete_target(&self, path: &Path, mode: DeleteMode) -> DeleteTarget {
        let snap = self.session.snapshot();
        let ordered_files = snap.document.files.to_vec();
        let current_index = ordered_files
            .iter()
            .position(|candidate| candidate == path)
            .or(snap.document.current_index)
            .unwrap_or(0);
        let source_dir = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        let linked_companions = companions_with_fallback_with_preference(
            &self.ui_state.paired_index,
            path,
            snap.config.group_paired_files,
            snap.config.grouping_preference,
        );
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
    ///
    /// Returns `true` when an active slideshow was stopped: `Command::SlideshowStop` then writes
    /// the `SlideshowStopped` OSD hint directly, so the shell must refresh the shared auto-dismiss
    /// deadline instead of leaving that fresh hint untracked or on an older timer.
    fn stop_slideshow_for_delete(&mut self) -> bool {
        let was_active = self.session.snapshot().playback.slideshow.active;
        let _ = self.session.dispatch(Command::SlideshowStop);
        self.media_jobs.slideshow_tick_task = None;
        was_active
    }

    fn present_delete_dialog(&mut self, dialog: DeleteDialog) -> DeleteFollowUp {
        if !open_delete_dialog(self.ui_state, dialog) {
            return DeleteFollowUp {
                notify: false,
                refresh_osd: false,
                close_overflow_menus: false,
                post: None,
            };
        }
        let refresh_osd = self.stop_slideshow_for_delete();
        self.ui_state.active_top_panel = None;
        let _ = self.session.dispatch(Command::CloseOverlays);
        DeleteFollowUp {
            notify: true,
            refresh_osd,
            close_overflow_menus: true,
            post: None,
        }
    }

    fn execute_delete(&mut self, target: DeleteTarget) -> DeleteFollowUp {
        let DeleteTarget {
            path,
            mode,
            ordered_files,
            current_index,
            source_dir,
            linked_companions,
        } = target;

        let refresh_osd = self.prepare_for_delete(&path);

        let outcome =
            classify_delete_result(path.clone(), mode, self.host.delete_file(&path, mode));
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
                let toast = self.translator.t(match mode {
                    DeleteMode::RecycleBin => "delete-moved-to-trash-toast",
                    DeleteMode::Permanent => "delete-permanently-toast",
                });
                DeleteFollowUp {
                    notify: true,
                    refresh_osd,
                    close_overflow_menus: false,
                    post: Some(DeletePostAction::Success(DeleteSuccessFollowUp {
                        source_dir,
                        ordered_files,
                        current_index,
                        deleted_path,
                        toast,
                    })),
                }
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
                if !open_trash_unsupported_dialog(self.ui_state, rejected_target, reason.clone()) {
                    let msg = self.translator.t_args(
                        "delete-failed-toast",
                        &[("error", fluent_bundle::FluentValue::from(reason))],
                    );
                    DeleteFollowUp {
                        notify: true,
                        refresh_osd,
                        close_overflow_menus: false,
                        post: Some(DeletePostAction::Toast(msg)),
                    }
                } else {
                    DeleteFollowUp {
                        notify: true,
                        refresh_osd,
                        close_overflow_menus: false,
                        post: None,
                    }
                }
            }
            DeleteOutcome::Failed { message, .. } => {
                let msg = self.translator.t_args(
                    "delete-failed-toast",
                    &[("error", fluent_bundle::FluentValue::from(message))],
                );
                DeleteFollowUp {
                    notify: true,
                    refresh_osd,
                    close_overflow_menus: false,
                    post: Some(DeletePostAction::Toast(msg)),
                }
            }
        }
    }

    /// Stop timers and release presenter/prefetch references before deletion.
    fn prepare_for_delete(&mut self, path: &Path) -> bool {
        let refresh_osd = self.stop_slideshow_for_delete();
        self.media_jobs.active_animation = None;
        self.media_jobs.active_anim_probe_task = None;
        self.media_jobs.anim_tick_task = None;
        if let Some(id) = self.render.last_primary_id.take() {
            self.render.presenter.evict_image(id);
        }
        if let Some(id) = self.render.last_secondary_id.take() {
            self.render.presenter.evict_image(id);
        }
        self.render.last_render_key = None;
        if let Some(pool) = self.prefetch_pool {
            self.media_jobs.prefetch_generation =
                self.media_jobs.prefetch_generation.wrapping_add(1);
            pool.cancel_older_than(self.media_jobs.prefetch_generation);
            let _ = pool.take_if_ready(path);
        }
        self.media_jobs.prefetched = None;
        refresh_osd
    }
}

impl ViewerShell {
    fn delete_runtime(&mut self) -> DeleteRuntime<'_> {
        DeleteRuntime {
            session: &mut self.session,
            ui_state: &mut self.ui_state,
            media_jobs: &mut self.media_jobs,
            render: &mut self.render,
            prefetch_pool: &self.media.prefetch_pool,
            host: &self.host,
            translator: &self.translator,
            debug_log: self.debug_log,
        }
    }

    fn finish_delete_follow_up(
        &mut self,
        follow_up: DeleteFollowUp,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        // The delete runtime dispatches `SlideshowStop` directly into the session; refresh the
        // shared OSD deadline here when that wrote a fresh hint so it cannot stay untracked.
        if follow_up.refresh_osd {
            self.refresh_osd_dismiss(cx);
        }
        if follow_up.close_overflow_menus {
            let _ = self.close_overflow_menus(cx);
        }
        if follow_up.notify {
            cx.notify();
        }
        match follow_up.post {
            Some(DeletePostAction::Success(success)) => {
                self.refresh_after_move(
                    &success.source_dir,
                    &success.ordered_files,
                    success.current_index,
                    &success.deleted_path,
                    window,
                    cx,
                );
                self.invalidate_paired_index(cx);
                self.show_ui_toast(success.toast, cx);
            }
            Some(DeletePostAction::Toast(msg)) => {
                self.show_ui_toast(msg, cx);
            }
            None => {}
        }
    }

    /// Apply `Effect::DeleteCurrent { path, mode }` by opening the confirmation dialog or
    /// executing immediately when confirmation is disabled for Recycle Bin deletion.
    pub(super) fn handle_delete_effect(
        &mut self,
        path: PathBuf,
        mode: DeleteMode,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let follow_up = self.delete_runtime().handle_delete_effect(path, mode);
        self.finish_delete_follow_up(follow_up, window, cx);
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
        let follow_up = self.delete_runtime().execute_delete(confirmed.target);
        self.finish_delete_follow_up(follow_up, window, cx);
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
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use gpui::{App, Task, Window};
    use rv_core::{
        AppConfig, BookmarkEntry, Command, DeleteFileError, DeleteMode, DocumentList,
        GroupingPreference, OsdHint, ViewerSession,
    };

    use super::{DeletePostAction, DeleteRuntime};
    use crate::dialogs::group_labels::PairedIndex;
    use crate::i18n::Translator;
    use crate::shell::{HostPlatform, MediaJobTracker, MoveFileFailure, RenderCoordinator};
    use crate::ui_actions::{
        OsdDismissTransition, ShellUiState, UiModalKind, arm_osd_dismiss, observe_osd_hint,
        take_osd_dismiss_deadline,
    };

    struct RecordingDeleteHost {
        deleted: Mutex<Vec<(PathBuf, DeleteMode)>>,
        fail_delete: bool,
    }

    impl RecordingDeleteHost {
        fn new(fail_delete: bool) -> Self {
            Self {
                deleted: Mutex::new(Vec::new()),
                fail_delete,
            }
        }

        fn deleted_calls(&self) -> Vec<(PathBuf, DeleteMode)> {
            self.deleted.lock().expect("lock deleted").clone()
        }
    }

    impl HostPlatform for RecordingDeleteHost {
        fn persist_config(&self, _config: &AppConfig) {}
        fn persist_bookmarks(&self, _bookmarks: &[BookmarkEntry]) {}

        fn delete_file(
            &self,
            path: &std::path::Path,
            mode: DeleteMode,
        ) -> Result<(), DeleteFileError> {
            self.deleted
                .lock()
                .expect("lock deleted")
                .push((path.to_path_buf(), mode));
            if self.fail_delete {
                Err(DeleteFileError::Io {
                    kind: std::io::ErrorKind::PermissionDenied,
                    message: "denied".to_owned(),
                })
            } else {
                Ok(())
            }
        }

        fn copy_file(
            &self,
            _src: &std::path::Path,
            _dest_dir: &std::path::Path,
        ) -> std::io::Result<std::path::PathBuf> {
            Err(std::io::Error::other("unused"))
        }

        fn move_file(
            &self,
            _src: &std::path::Path,
            _dest_dir: &std::path::Path,
        ) -> Result<std::path::PathBuf, MoveFileFailure> {
            Err(MoveFileFailure::Failed("unused".to_owned()))
        }

        fn find_sibling_folder(
            &self,
            _path: &std::path::Path,
            _next: bool,
        ) -> Option<std::path::PathBuf> {
            None
        }
        fn open_logs_dir(&self) {}
        fn reveal_in_file_manager(&self, _path: &std::path::Path) {}
        fn open_external_target(&self, _target: &str) {}
        fn open_directory(&self, _path: &std::path::Path) {}
        fn set_always_on_top(&self, _window: &mut Window, _on_top: bool) {}
        fn toggle_maximize(&self, _window: &mut Window) {}
        fn spawn_window(&self, _path: Option<std::path::PathBuf>, _cx: &mut App) {}
    }

    fn active_slideshow_session(confirm_delete_to_trash: bool) -> ViewerSession {
        let files = vec![
            std::path::PathBuf::from("album/a.png"),
            std::path::PathBuf::from("album/b.png"),
        ];
        let mut session = ViewerSession::with_config(AppConfig {
            confirm_delete_to_trash,
            ..AppConfig::default()
        });
        let _ = session.with_open_list(DocumentList::from_paths(files, Some(0)));
        let _ = session.dispatch(Command::SlideshowStart { interval_secs: 2 });
        assert!(session.snapshot().playback.slideshow.active);
        session
    }

    #[test]
    fn handle_delete_effect_confirm_dialog_path_stops_active_slideshow_and_clears_tick_task() {
        let mut session = active_slideshow_session(true);
        let mut ui_state = ShellUiState {
            menu_overflow_open: true,
            hover_bar_overflow_open: true,
            ..ShellUiState::default()
        };
        let mut media_jobs = MediaJobTracker {
            slideshow_tick_task: Some(Task::ready(())),
            ..MediaJobTracker::default()
        };
        let mut render = RenderCoordinator::new(None);
        let host_impl = Arc::new(RecordingDeleteHost::new(false));
        let host: Arc<dyn HostPlatform> = host_impl.clone();
        let translator = Translator::new("en");

        assert!(session.snapshot().playback.slideshow.active);
        assert!(media_jobs.slideshow_tick_task.is_some());

        let follow_up = {
            let mut runtime = DeleteRuntime {
                session: &mut session,
                ui_state: &mut ui_state,
                media_jobs: &mut media_jobs,
                render: &mut render,
                prefetch_pool: &None,
                host: &host,
                translator: &translator,
                debug_log: false,
            };
            runtime.handle_delete_effect(
                std::path::PathBuf::from("album/a.png"),
                DeleteMode::RecycleBin,
            )
        };

        assert!(follow_up.notify);
        assert!(
            follow_up.refresh_osd,
            "stopping an active slideshow writes a fresh SlideshowStopped hint and must refresh its OSD deadline"
        );
        assert!(
            follow_up.close_overflow_menus,
            "confirm dialog path must ask the shell to close open overflow menus"
        );
        assert!(
            ui_state.menu_overflow_open && ui_state.hover_bar_overflow_open,
            "overflow flags remain set until finish_delete_follow_up runs close_overflow_menus(cx)"
        );
        assert_eq!(
            session.snapshot().osd_hint,
            Some(&OsdHint::SlideshowStopped)
        );
        assert!(follow_up.post.is_none());
        assert_eq!(ui_state.active_modal, UiModalKind::DeleteConfirm);
        assert!(
            !session.snapshot().playback.slideshow.active,
            "confirm dialog delete path must stop active slideshow"
        );
        assert!(
            media_jobs.slideshow_tick_task.is_none(),
            "confirm dialog delete path must clear slideshow_tick_task"
        );
        assert!(host_impl.deleted_calls().is_empty());
    }

    #[test]
    fn handle_delete_effect_skip_confirm_direct_delete_stops_active_slideshow_and_clears_tick_task()
    {
        for fail_delete in [false, true] {
            let mut session = active_slideshow_session(false);
            let mut ui_state = ShellUiState::default();
            let mut media_jobs = MediaJobTracker {
                slideshow_tick_task: Some(Task::ready(())),
                ..MediaJobTracker::default()
            };
            let mut render = RenderCoordinator::new(None);
            let host_impl = Arc::new(RecordingDeleteHost::new(fail_delete));
            let host: Arc<dyn HostPlatform> = host_impl.clone();
            let translator = Translator::new("en");

            assert!(session.snapshot().playback.slideshow.active);
            assert!(media_jobs.slideshow_tick_task.is_some());

            let target_path = std::path::PathBuf::from("album/a.png");
            let follow_up = {
                let mut runtime = DeleteRuntime {
                    session: &mut session,
                    ui_state: &mut ui_state,
                    media_jobs: &mut media_jobs,
                    render: &mut render,
                    prefetch_pool: &None,
                    host: &host,
                    translator: &translator,
                    debug_log: false,
                };
                runtime.handle_delete_effect(target_path.clone(), DeleteMode::RecycleBin)
            };

            assert!(follow_up.notify);
            assert!(
                follow_up.refresh_osd,
                "the direct delete path (fail={fail_delete}) must refresh the OSD deadline for the fresh SlideshowStopped hint"
            );
            assert!(
                !follow_up.close_overflow_menus,
                "direct delete path (fail={fail_delete}) does not open a dialog"
            );
            assert_eq!(
                session.snapshot().osd_hint,
                Some(&OsdHint::SlideshowStopped)
            );
            assert_eq!(ui_state.active_modal, UiModalKind::None);
            assert!(
                !session.snapshot().playback.slideshow.active,
                "direct delete path (fail={fail_delete}) must stop active slideshow"
            );
            assert!(
                media_jobs.slideshow_tick_task.is_none(),
                "direct delete path (fail={fail_delete}) must clear slideshow_tick_task"
            );
            assert_eq!(
                host_impl.deleted_calls(),
                vec![(target_path, DeleteMode::RecycleBin)]
            );
            if fail_delete {
                assert!(matches!(follow_up.post, Some(DeletePostAction::Toast(_))));
            } else {
                assert!(matches!(follow_up.post, Some(DeletePostAction::Success(_))));
            }
        }
    }

    #[test]
    fn delete_with_inactive_slideshow_does_not_request_an_osd_refresh() {
        for confirm_delete_to_trash in [true, false] {
            let mut session = ViewerSession::with_config(AppConfig {
                confirm_delete_to_trash,
                ..AppConfig::default()
            });
            let files = vec![
                std::path::PathBuf::from("album/a.png"),
                std::path::PathBuf::from("album/b.png"),
            ];
            let _ = session.with_open_list(DocumentList::from_paths(files, Some(0)));
            let _ = session.dispatch(Command::SlideshowStart { interval_secs: 2 });
            let _ = session.dispatch(Command::SlideshowStop);
            assert!(!session.snapshot().playback.slideshow.active);
            assert_eq!(
                session.snapshot().osd_hint,
                Some(&OsdHint::SlideshowStopped),
                "the earlier SlideshowStop hint stays live while the slideshow is inactive"
            );

            let mut ui_state = ShellUiState::default();
            let mut media_jobs = MediaJobTracker::default();
            let mut render = RenderCoordinator::new(None);
            let host: Arc<dyn HostPlatform> = Arc::new(RecordingDeleteHost::new(false));
            let translator = Translator::new("en");
            let follow_up = {
                let mut runtime = DeleteRuntime {
                    session: &mut session,
                    ui_state: &mut ui_state,
                    media_jobs: &mut media_jobs,
                    render: &mut render,
                    prefetch_pool: &None,
                    host: &host,
                    translator: &translator,
                    debug_log: false,
                };
                runtime.handle_delete_effect(
                    std::path::PathBuf::from("album/a.png"),
                    DeleteMode::RecycleBin,
                )
            };

            assert!(
                !follow_up.refresh_osd,
                "an inactive slideshow stop writes no new hint (confirm={confirm_delete_to_trash}), so it must not extend the OSD deadline"
            );
            assert_eq!(
                session.snapshot().osd_hint,
                Some(&OsdHint::SlideshowStopped),
                "the existing hint is left untouched when stopping an inactive slideshow"
            );
        }
    }

    #[test]
    fn delete_osd_refresh_and_companion_clear_keep_timer_generations_in_sync() {
        // Delete path: stopping an active slideshow writes a fresh SlideshowStopped hint and
        // refreshes the deadline, so the pre-delete generation cannot clear the new hint early.
        let mut generation = 0_u64;
        let mut armed = false;
        let pre_delete = arm_osd_dismiss(&mut generation, &mut armed);
        let after_slideshow_stop = arm_osd_dismiss(&mut generation, &mut armed);
        assert_ne!(pre_delete, after_slideshow_stop);
        assert!(
            !take_osd_dismiss_deadline(&mut generation, &mut armed, pre_delete),
            "the pre-delete deadline must not clear the fresh SlideshowStopped hint"
        );
        assert!(armed, "the refreshed deadline stays armed until it fires");
        assert!(take_osd_dismiss_deadline(
            &mut generation,
            &mut armed,
            after_slideshow_stop
        ));

        // Companion-skip path: clearing the hint reconciles immediately. The pending timer is
        // cancelled, so it can neither stay armed nor clear a hint shown later.
        let before_clear = arm_osd_dismiss(&mut generation, &mut armed);
        assert_eq!(
            observe_osd_hint(&mut generation, &mut armed, false),
            OsdDismissTransition::Cancel
        );
        assert!(!armed);
        assert!(!take_osd_dismiss_deadline(
            &mut generation,
            &mut armed,
            before_clear
        ));
        let OsdDismissTransition::Arm(new_hint_generation) =
            observe_osd_hint(&mut generation, &mut armed, true)
        else {
            panic!("a hint shown after the companion-skip clear must arm a new timer");
        };
        assert!(
            !take_osd_dismiss_deadline(&mut generation, &mut armed, before_clear),
            "the cancelled companion-skip timer must not clear the newer hint"
        );
        assert!(take_osd_dismiss_deadline(
            &mut generation,
            &mut armed,
            new_hint_generation
        ));
    }

    #[test]
    fn capture_delete_target_uses_snapshot_grouping_preference_for_linked_companions() {
        let dir = std::path::PathBuf::from("album");
        let jpg = dir.join("shot.JPG");
        let cr2 = dir.join("shot.CR2");
        let dng = dir.join("shot.DNG");
        let dirs = std::collections::BTreeSet::from([dir]);
        let candidates = vec![jpg.clone(), cr2.clone(), dng.clone()];

        let mut session = ViewerSession::with_config(AppConfig {
            group_paired_files: true,
            grouping_preference: GroupingPreference::RawFirst,
            ..AppConfig::default()
        });
        let _ = session.with_open_list(DocumentList::from_paths(candidates.clone(), Some(1)));
        let mut ui_state = ShellUiState {
            paired_index: PairedIndex::build_with_preference(
                &candidates,
                dirs,
                GroupingPreference::RawFirst,
            ),
            ..ShellUiState::default()
        };
        let mut media_jobs = MediaJobTracker::default();
        let mut render = RenderCoordinator::new(None);
        let host: Arc<dyn HostPlatform> = Arc::new(RecordingDeleteHost::new(false));
        let translator = Translator::new("en");

        let runtime = DeleteRuntime {
            session: &mut session,
            ui_state: &mut ui_state,
            media_jobs: &mut media_jobs,
            render: &mut render,
            prefetch_pool: &None,
            host: &host,
            translator: &translator,
            debug_log: false,
        };
        let target = runtime.capture_delete_target(&cr2, DeleteMode::RecycleBin);
        assert_eq!(target.linked_companions, vec![dng, jpg]);
    }
}
