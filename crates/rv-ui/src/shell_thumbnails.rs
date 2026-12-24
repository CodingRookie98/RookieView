// SPDX-License-Identifier: GPL-3.0-only
//! Non-render scheduling helpers: paired-file candidate cache and thumbnail filmstrip polling.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{AsyncApp, Context, WeakEntity, Window};

use super::{ThumbnailFrame, ThumbnailOutcome, ViewerShell};
use crate::dialogs::file_navigator_strip::{
    compute_strip_window, should_continue_thumbnail_poll, strip_request_paths,
};
use crate::dialogs::group_labels::{PairedIndex, scan_paired_dirs};
use crate::ui_actions::UiModalKind;

fn accept_paired_scan(generation: u64, current_generation: u64, grouped: bool) -> bool {
    grouped && generation == current_generation
}

fn apply_thumbnail_outcome(
    frames: &mut BTreeMap<PathBuf, ThumbnailFrame>,
    failures: &mut BTreeSet<PathBuf>,
    path: &Path,
    outcome: ThumbnailOutcome,
) -> bool {
    match outcome {
        ThumbnailOutcome::Ready(frame) if frame.is_valid() => {
            let removed_failure = failures.remove(path);
            let inserted = frames.insert(path.to_path_buf(), frame).is_none();
            removed_failure || inserted
        }
        ThumbnailOutcome::Ready(_) | ThumbnailOutcome::Failed => {
            let removed_frame = frames.remove(path).is_some();
            let inserted_failure = failures.insert(path.to_path_buf());
            removed_frame || inserted_failure
        }
        ThumbnailOutcome::Pending => failures.remove(path),
    }
}

impl ViewerShell {
    /// Refresh the language-independent paired index when grouping is enabled; clears it when
    /// grouping is off. Only directory-set changes trigger an asynchronous rescan.
    pub(super) fn refresh_paired_candidates(&mut self, cx: &mut Context<Self>) {
        let (enabled, files) = {
            let snap = self.session.snapshot();
            (snap.group_paired_files, snap.files.to_vec())
        };
        if !enabled {
            self.media_jobs.paired_scan_generation =
                self.media_jobs.paired_scan_generation.wrapping_add(1);
            self.media_jobs.paired_scan_dirs_key.clear();
            self.ui_state.paired_index.clear();
            return;
        }
        let dirs: BTreeSet<PathBuf> = files
            .iter()
            .filter_map(|path| {
                path.parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .map(Path::to_path_buf)
            })
            .collect();
        if dirs == self.media_jobs.paired_scan_dirs_key {
            return;
        }
        self.media_jobs.paired_scan_generation =
            self.media_jobs.paired_scan_generation.wrapping_add(1);
        let generation = self.media_jobs.paired_scan_generation;
        self.media_jobs.paired_scan_dirs_key = dirs.clone();
        let dirs_for_task = dirs.clone();
        let dirs_for_scan = dirs;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let candidates = cx
                .background_executor()
                .spawn(async move { scan_paired_dirs(&dirs_for_scan) })
                .await;
            let _ = this.update(cx, |view, cx| {
                if !accept_paired_scan(
                    generation,
                    view.media_jobs.paired_scan_generation,
                    view.session.snapshot().group_paired_files,
                ) || view.media_jobs.paired_scan_dirs_key != dirs_for_task
                {
                    return;
                }
                view.ui_state.paired_index = PairedIndex::build(&candidates, dirs_for_task);
                cx.notify();
            });
        })
        .detach();
    }

    /// Drop paired state and force a fresh async scan for the current directory set.
    pub(super) fn invalidate_paired_index(&mut self, cx: &mut Context<Self>) {
        self.media_jobs.paired_scan_generation =
            self.media_jobs.paired_scan_generation.wrapping_add(1);
        self.media_jobs.paired_scan_dirs_key.clear();
        self.ui_state.paired_index.clear();
        self.refresh_paired_candidates(cx);
    }

    /// Request thumbnails only for the current filmstrip window plus its bounded neighbors.
    pub(super) fn refresh_thumbnail_strip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.media_jobs.thumbnail_generation = self.media_jobs.thumbnail_generation.wrapping_add(1);
        let generation = self.media_jobs.thumbnail_generation;
        let request_paths = {
            let snap = self.session.snapshot();
            let selected = self.ui_state.file_nav_selected;
            let strip_window = compute_strip_window(snap.files.len(), selected);
            strip_request_paths(snap.files, &strip_window)
        };
        self.ui_state
            .thumbnail_frames
            .retain(|path, _| request_paths.iter().any(|candidate| candidate == path));
        self.ui_state
            .thumbnail_failures
            .retain(|path| request_paths.iter().any(|candidate| candidate == path));
        self.thumbnail_render_cache
            .borrow_mut()
            .retain_paths(&request_paths, |old| {
                let _ = window.drop_image(old);
            });
        self.ui_state.thumbnail_pool_attached = self.media.thumbnail_pool.is_some();
        if let Some(pool) = self.media.thumbnail_pool.clone() {
            pool.cancel_older_than(generation);
            pool.request_window(generation, request_paths);
        } else {
            self.ui_state.thumbnail_frames.clear();
            self.ui_state.thumbnail_failures.clear();
            self.thumbnail_render_cache.borrow_mut().clear_with(|old| {
                let _ = window.drop_image(old);
            });
        }
        self.start_thumbnail_poll_task(cx);
        cx.notify();
    }

    /// Start a lightweight polling task that harvests ready frames for the bounded strip window.
    pub(super) fn start_thumbnail_poll_task(&mut self, cx: &mut Context<Self>) {
        if self.media.thumbnail_pool.is_none()
            || self.ui_state.active_modal != UiModalKind::FileNavigator
        {
            return;
        }
        self.media_jobs.thumbnail_poll_generation =
            self.media_jobs.thumbnail_poll_generation.wrapping_add(1);
        let poll_generation = self.media_jobs.thumbnail_poll_generation;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let keep_going = this
                    .update(cx, |view, cx| {
                        view.poll_thumbnail_frames(poll_generation, cx)
                    })
                    .unwrap_or(false);
                if !keep_going {
                    return;
                }
            }
        })
        .detach();
    }

    fn poll_thumbnail_frames(&mut self, poll_generation: u64, cx: &mut Context<Self>) -> bool {
        if self.ui_state.active_modal != UiModalKind::FileNavigator
            || self.media_jobs.thumbnail_poll_generation != poll_generation
        {
            return false;
        }
        let Some(pool) = self.media.thumbnail_pool.clone() else {
            return false;
        };
        let snap = self.session.snapshot();
        let selected = self.ui_state.file_nav_selected;
        let strip_window = compute_strip_window(snap.files.len(), selected);
        let request_paths = strip_request_paths(snap.files, &strip_window);
        let mut changed = false;
        for path in &request_paths {
            if self
                .ui_state
                .thumbnail_frames
                .get(path)
                .is_some_and(ThumbnailFrame::is_valid)
            {
                continue;
            }
            let outcome = pool.get_outcome(path);
            if matches!(outcome, ThumbnailOutcome::Pending)
                && self.ui_state.thumbnail_failures.contains(path)
            {
                pool.request_window(self.media_jobs.thumbnail_generation, vec![path.clone()]);
            }
            if apply_thumbnail_outcome(
                &mut self.ui_state.thumbnail_frames,
                &mut self.ui_state.thumbnail_failures,
                path,
                outcome,
            ) {
                changed = true;
            }
        }
        if changed {
            cx.notify();
        }
        should_continue_thumbnail_poll(
            &request_paths,
            &self.ui_state.thumbnail_frames,
            &self.ui_state.thumbnail_failures,
        )
    }

    /// Drop cached frames and render handles, and invalidate any in-flight strip request.
    pub(super) fn clear_thumbnail_strip(&mut self, window: &mut Window) {
        self.media_jobs.thumbnail_generation = self.media_jobs.thumbnail_generation.wrapping_add(1);
        self.media_jobs.thumbnail_poll_generation =
            self.media_jobs.thumbnail_poll_generation.wrapping_add(1);
        self.ui_state.thumbnail_frames.clear();
        self.ui_state.thumbnail_failures.clear();
        self.thumbnail_render_cache.borrow_mut().clear_with(|old| {
            let _ = window.drop_image(old);
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{accept_paired_scan, apply_thumbnail_outcome};
    use crate::shell::{ThumbnailFrame, ThumbnailOutcome};
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::{Path, PathBuf};

    fn valid_frame() -> ThumbnailFrame {
        ThumbnailFrame {
            width: 1,
            height: 1,
            rgba8: Arc::from([1u8, 2, 3, 4]),
        }
    }

    fn invalid_frame() -> ThumbnailFrame {
        ThumbnailFrame {
            width: 0,
            height: 0,
            rgba8: Arc::from([]),
        }
    }

    #[test]
    fn failed_thumbnail_recovers_on_ready_or_pending_outcome() {
        let path = PathBuf::from("thumb.png");
        let mut frames = BTreeMap::new();
        let mut failures = BTreeSet::from([path.clone()]);
        assert!(apply_thumbnail_outcome(
            &mut frames,
            &mut failures,
            &path,
            ThumbnailOutcome::Ready(valid_frame()),
        ));
        assert!(!failures.contains(&path));
        assert!(frames.contains_key(&path));

        frames.clear();
        failures.insert(path.clone());
        assert!(apply_thumbnail_outcome(
            &mut frames,
            &mut failures,
            &path,
            ThumbnailOutcome::Pending,
        ));
        assert!(!failures.contains(&path));
        assert!(!apply_thumbnail_outcome(
            &mut frames,
            &mut failures,
            &path,
            ThumbnailOutcome::Pending,
        ));
    }

    #[test]
    fn invalid_frame_marks_failure_once_and_valid_frame_clears_it() {
        let path = Path::new("bad.png");
        let mut frames = BTreeMap::new();
        let mut failures = BTreeSet::new();
        assert!(apply_thumbnail_outcome(
            &mut frames,
            &mut failures,
            path,
            ThumbnailOutcome::Ready(invalid_frame()),
        ));
        assert!(failures.contains(Path::new("bad.png")));
        assert!(!apply_thumbnail_outcome(
            &mut frames,
            &mut failures,
            path,
            ThumbnailOutcome::Failed,
        ));
        assert!(apply_thumbnail_outcome(
            &mut frames,
            &mut failures,
            path,
            ThumbnailOutcome::Ready(valid_frame()),
        ));
        assert!(!failures.contains(Path::new("bad.png")));
        assert!(frames.contains_key(Path::new("bad.png")));
    }

    #[test]
    fn stale_paired_scan_generation_is_ignored() {
        assert!(!accept_paired_scan(1, 2, true));
        assert!(!accept_paired_scan(1, 1, false));
        assert!(accept_paired_scan(2, 2, true));
    }
}
