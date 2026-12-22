// SPDX-License-Identifier: GPL-3.0-only
//! Non-render scheduling helpers: paired-file candidate cache and thumbnail filmstrip polling.

use std::time::Duration;

use gpui::{AsyncApp, Context, WeakEntity};

use super::{ThumbnailOutcome, ViewerShell};
use crate::dialogs::file_navigator_strip::{
    compute_strip_window, strip_request_paths, strip_request_range,
};
use crate::dialogs::group_labels::scan_paired_candidates;
use crate::ui_actions::UiModalKind;

impl ViewerShell {
    /// Refresh paired-file candidates (document list + same-directory companions) when grouping
    /// is enabled; clears the cache when grouping is off. Never called from `render`.
    pub(super) fn refresh_paired_candidates(&mut self) {
        let (enabled, needs_scan) = {
            let snap = self.session.snapshot();
            (
                snap.group_paired_files,
                snap.files != self.ui_state.paired_candidates_key.as_slice(),
            )
        };
        if !enabled {
            if !self.ui_state.paired_candidates.is_empty() {
                self.ui_state.paired_candidates.clear();
            }
            if !self.ui_state.paired_candidates_key.is_empty() {
                self.ui_state.paired_candidates_key.clear();
            }
            return;
        }
        if !needs_scan {
            return;
        }
        let files = self.session.snapshot().files.to_vec();
        self.ui_state.paired_candidates = scan_paired_candidates(&files);
        self.ui_state.paired_candidates_key = files;
    }

    /// Request thumbnails only for the current filmstrip window plus its bounded neighbors.
    pub(super) fn refresh_thumbnail_strip(&mut self, cx: &mut Context<Self>) {
        self.thumbnail_generation = self.thumbnail_generation.wrapping_add(1);
        let generation = self.thumbnail_generation;
        let request_paths = {
            let snap = self.session.snapshot();
            let selected = self.ui_state.file_nav_selected;
            let window = compute_strip_window(snap.files.len(), selected);
            strip_request_paths(snap.files, &window)
        };
        self.ui_state
            .thumbnail_frames
            .retain(|path, _| request_paths.iter().any(|candidate| candidate == path));
        self.ui_state
            .thumbnail_failures
            .retain(|path| request_paths.iter().any(|candidate| candidate == path));
        self.ui_state.thumbnail_pool_attached = self.thumbnail_pool.is_some();
        if let Some(pool) = self.thumbnail_pool.clone() {
            pool.cancel_older_than(generation);
            pool.request_window(generation, request_paths);
        } else {
            self.ui_state.thumbnail_frames.clear();
            self.ui_state.thumbnail_failures.clear();
        }
        cx.notify();
    }

    /// Start a lightweight polling task that harvests ready frames for the bounded strip window.
    pub(super) fn start_thumbnail_poll_task(&mut self, cx: &mut Context<Self>) {
        if self.thumbnail_pool.is_none() || self.ui_state.active_modal != UiModalKind::FileNavigator
        {
            return;
        }
        self.thumbnail_poll_generation = self.thumbnail_poll_generation.wrapping_add(1);
        let poll_generation = self.thumbnail_poll_generation;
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
            || self.thumbnail_poll_generation != poll_generation
        {
            return false;
        }
        let Some(pool) = self.thumbnail_pool.clone() else {
            return false;
        };
        let snap = self.session.snapshot();
        let selected = self.ui_state.file_nav_selected;
        let window = compute_strip_window(snap.files.len(), selected);
        let request_range = strip_request_range(snap.files.len(), &window);
        let mut changed = false;
        for index in request_range {
            let Some(path) = snap.files.get(index) else {
                continue;
            };
            if self.ui_state.thumbnail_frames.contains_key(path)
                || self.ui_state.thumbnail_failures.contains(path)
            {
                continue;
            }
            match pool.get_outcome(path) {
                ThumbnailOutcome::Ready(frame) if frame.is_valid() => {
                    self.ui_state.thumbnail_failures.remove(path);
                    self.ui_state.thumbnail_frames.insert(path.clone(), frame);
                    changed = true;
                }
                ThumbnailOutcome::Ready(_) | ThumbnailOutcome::Failed => {
                    self.ui_state.thumbnail_frames.remove(path);
                    self.ui_state.thumbnail_failures.insert(path.clone());
                    changed = true;
                }
                ThumbnailOutcome::Pending => {}
            }
        }
        if changed {
            cx.notify();
        }
        true
    }

    /// Drop cached frames and invalidate any in-flight strip generation.
    pub(super) fn clear_thumbnail_strip(&mut self) {
        self.thumbnail_generation = self.thumbnail_generation.wrapping_add(1);
        self.thumbnail_poll_generation = self.thumbnail_poll_generation.wrapping_add(1);
        self.ui_state.thumbnail_frames.clear();
        self.ui_state.thumbnail_failures.clear();
    }
}
