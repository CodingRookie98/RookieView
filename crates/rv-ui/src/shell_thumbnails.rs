// SPDX-License-Identifier: GPL-3.0-only
//! Non-render scheduling helpers: paired-file candidate cache and thumbnail filmstrip polling.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{AsyncApp, Context, WeakEntity};

use super::{ThumbnailOutcome, ViewerShell};
use crate::dialogs::file_navigator_strip::{
    compute_strip_window, strip_request_paths, strip_request_range,
};
use crate::dialogs::group_labels::{PairedIndex, scan_paired_dirs};
use crate::ui_actions::UiModalKind;

fn accept_paired_scan(generation: u64, current_generation: u64, grouped: bool) -> bool {
    grouped && generation == current_generation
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
            self.paired_scan_generation = self.paired_scan_generation.wrapping_add(1);
            self.paired_scan_dirs_key.clear();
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
        if dirs == self.paired_scan_dirs_key {
            return;
        }
        self.paired_scan_generation = self.paired_scan_generation.wrapping_add(1);
        let generation = self.paired_scan_generation;
        self.paired_scan_dirs_key = dirs.clone();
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
                    view.paired_scan_generation,
                    view.session.snapshot().group_paired_files,
                ) || view.paired_scan_dirs_key != dirs_for_task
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
        self.paired_scan_generation = self.paired_scan_generation.wrapping_add(1);
        self.paired_scan_dirs_key.clear();
        self.ui_state.paired_index.clear();
        self.refresh_paired_candidates(cx);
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

#[cfg(test)]
mod tests {
    use super::accept_paired_scan;

    #[test]
    fn stale_paired_scan_generation_is_ignored() {
        assert!(!accept_paired_scan(1, 2, true));
        assert!(!accept_paired_scan(1, 1, false));
        assert!(accept_paired_scan(2, 2, true));
    }
}
