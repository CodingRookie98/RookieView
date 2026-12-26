// SPDX-License-Identifier: GPL-3.0-only
//! Lazy child entity for the `Enter` file navigator modal.
//!
//! List and Grid views are both backed by `gpui::uniform_list` (Grid rows are chunked into
//! fixed-height uniform rows), so arbitrarily large directories render in O(visible items).
//! The list closures capture only a `WeakEntity<FileNavigatorView>`; visible range changes
//! request thumbnails from the injected provider while the filmstrip owns its local render
//! cache and poll task. Closing the modal drops this entity and all local state/caches.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, AsyncApp, Context, IntoElement, Render, ScrollStrategy, Task,
    UniformListScrollHandle, WeakEntity, Window, div, prelude::*, px, rgb, uniform_list,
};
use rv_core::ViewSnapshot;

use super::file_navigator::{
    FILE_NAV_GRID_TILE_HEIGHT, FILE_NAV_VISIBLE_REQUEST_MARGIN, expand_visible_request_window,
    file_nav_grid_columns, file_nav_grid_row_count, file_nav_visible_file_range,
    render_nav_grid_tile, render_nav_list_row,
};
use super::file_navigator_chrome::build_header_footer;
use super::file_navigator_strip::{
    ThumbnailRenderCache, compute_strip_window, render_file_navigator_strip,
    should_continue_thumbnail_poll, strip_layout, strip_request_paths,
};
use super::modal_controls::{DialogActionHost, DialogActions, backdrop, card, viewport_dims};
use crate::i18n::Translator;
use crate::shell::{ThumbnailFrame, ThumbnailOutcome, ThumbnailProvider, ViewerShell};
use crate::theme::ThemePalette;
use crate::ui_actions::{FileNavViewMode, UiAction};

/// Poll interval for harvesting ready filmstrip thumbnails.
const THUMBNAIL_POLL_INTERVAL: Duration = Duration::from_millis(120);

/// Lazy file navigator modal entity owning selection, scroll handle, and thumbnail caches.
pub struct FileNavigatorView {
    parent: WeakEntity<ViewerShell>,
    view_mode: FileNavViewMode,
    selected: usize,
    grid_columns: usize,
    scroll_handle: UniformListScrollHandle,
    visible_files: Option<Range<usize>>,
    thumbnail_provider: Option<Arc<dyn ThumbnailProvider>>,
    thumbnail_frames: BTreeMap<PathBuf, ThumbnailFrame>,
    thumbnail_failures: BTreeSet<PathBuf>,
    thumbnail_cache: ThumbnailRenderCache,
    thumbnail_generation: u64,
    poll_generation: u64,
    poll_task: Option<Task<()>>,
}

impl FileNavigatorView {
    pub(crate) fn new(
        parent: WeakEntity<ViewerShell>,
        thumbnail_provider: Option<Arc<dyn ThumbnailProvider>>,
        view_mode: FileNavViewMode,
        selected: usize,
        initial_generation: u64,
        initial_poll_generation: u64,
    ) -> Self {
        Self {
            parent,
            view_mode,
            selected,
            grid_columns: file_nav_grid_columns(1200.0),
            scroll_handle: UniformListScrollHandle::new(),
            visible_files: None,
            thumbnail_provider,
            thumbnail_frames: BTreeMap::new(),
            thumbnail_failures: BTreeSet::new(),
            thumbnail_cache: ThumbnailRenderCache::default(),
            thumbnail_generation: initial_generation,
            poll_generation: initial_poll_generation,
            poll_task: None,
        }
    }

    fn scroll_target(&self, index: usize) -> usize {
        match self.view_mode {
            FileNavViewMode::List => index,
            FileNavViewMode::Grid => index / self.grid_columns.max(1),
        }
    }

    fn parent_file_count(&self, cx: &mut Context<Self>) -> usize {
        let Some(parent) = self.parent.upgrade() else {
            return 0;
        };
        parent.read_with(&*cx, |shell, _| {
            shell.session.snapshot().document.files.len()
        })
    }

    /// Local selection from a row click: updates this child and mirrors the host field.
    fn select_local(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let total = self.parent_file_count(cx);
        if total == 0 {
            return;
        }
        let index = index.min(total - 1);
        if self.selected == index {
            self.scroll_handle
                .scroll_to_item(self.scroll_target(index), ScrollStrategy::Nearest);
            return;
        }
        self.selected = index;
        self.scroll_handle
            .scroll_to_item(self.scroll_target(index), ScrollStrategy::Nearest);
        if let Some(parent) = self.parent.upgrade() {
            parent.update(cx, |shell, _| {
                shell.ui_state.file_nav_selected = index;
            });
        }
        self.refresh_strip_paths(window, cx);
    }

    /// Host-initiated selection (keyboard arrows): update this child without parent re-render.
    pub(crate) fn apply_host_selection(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected = index;
        self.scroll_handle
            .scroll_to_item(self.scroll_target(index), ScrollStrategy::Nearest);
        cx.notify();
    }

    fn apply_view_mode(
        &mut self,
        mode: FileNavViewMode,
        mirror_parent: bool,
        cx: &mut Context<Self>,
    ) {
        if self.view_mode == mode {
            return;
        }
        self.view_mode = mode;
        self.scroll_handle
            .scroll_to_item(self.scroll_target(self.selected), ScrollStrategy::Nearest);
        if mirror_parent && let Some(parent) = self.parent.upgrade() {
            parent.update(cx, |shell, _| {
                shell.ui_state.file_nav_view = mode;
            });
        }
        cx.notify();
    }

    /// Host-initiated view mode switch (no parent mirror re-lease).
    pub(crate) fn apply_host_view_mode(&mut self, mode: FileNavViewMode, cx: &mut Context<Self>) {
        self.apply_view_mode(mode, false, cx);
    }

    /// Compute the filmstrip window paths from the live session and refresh local thumbnails.
    fn refresh_strip_paths(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(parent) = self.parent.upgrade() else {
            return;
        };
        let paths = parent.read_with(&*cx, |shell, _| {
            let snap = shell.session.snapshot();
            let total = snap.document.files.len();
            let selected = if total == 0 {
                0
            } else {
                self.selected.min(total - 1)
            };
            let strip_window = compute_strip_window(total, selected);
            strip_request_paths(snap.document.files, &strip_window)
        });
        self.apply_strip_paths(paths, window, cx);
    }

    /// Apply a host-computed filmstrip request window (no parent read while parent is leased).
    pub(crate) fn apply_strip_paths(
        &mut self,
        strip_paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keep: BTreeSet<PathBuf> = strip_paths.iter().cloned().collect();
        self.thumbnail_frames.retain(|path, _| keep.contains(path));
        self.thumbnail_failures.retain(|path| keep.contains(path));
        let mut dropped = Vec::new();
        self.thumbnail_cache
            .retain_paths(&strip_paths, |old| dropped.push(old));
        for old in dropped {
            let _ = window.drop_image(old);
        }
        self.thumbnail_generation = self.thumbnail_generation.wrapping_add(1);
        let generation = self.thumbnail_generation;
        if let Some(provider) = self.thumbnail_provider.clone() {
            provider.cancel_older_than(generation);
            provider.request_window(generation, strip_paths);
        }
        self.start_thumbnail_poll(cx);
        cx.notify();
    }

    fn start_thumbnail_poll(&mut self, cx: &mut Context<Self>) {
        if self.thumbnail_provider.is_none() {
            self.poll_task = None;
            return;
        }
        self.poll_generation = self.poll_generation.wrapping_add(1);
        let poll_generation = self.poll_generation;
        self.poll_task = Some(
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                loop {
                    cx.background_executor()
                        .timer(THUMBNAIL_POLL_INTERVAL)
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
            }),
        );
    }

    fn poll_thumbnail_frames(&mut self, poll_generation: u64, cx: &mut Context<Self>) -> bool {
        if self.poll_generation != poll_generation {
            return false;
        }
        let Some(provider) = self.thumbnail_provider.clone() else {
            return false;
        };
        let Some(parent) = self.parent.upgrade() else {
            return false;
        };
        let request_paths = parent.read_with(&*cx, |shell, _| {
            let snap = shell.session.snapshot();
            let total = snap.document.files.len();
            let selected = if total == 0 {
                0
            } else {
                self.selected.min(total - 1)
            };
            let strip_window = compute_strip_window(total, selected);
            strip_request_paths(snap.document.files, &strip_window)
        });
        let mut changed = false;
        for path in &request_paths {
            if self
                .thumbnail_frames
                .get(path)
                .is_some_and(ThumbnailFrame::is_valid)
            {
                continue;
            }
            let outcome = provider.get_outcome(path);
            if matches!(outcome, ThumbnailOutcome::Pending)
                && self.thumbnail_failures.contains(path)
            {
                provider.request_window(self.thumbnail_generation, vec![path.clone()]);
            }
            if apply_thumbnail_outcome(
                &mut self.thumbnail_frames,
                &mut self.thumbnail_failures,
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
            &self.thumbnail_frames,
            &self.thumbnail_failures,
        )
    }

    /// Request thumbnails for a changed uniform-list visible range plus its bounded buffer.
    fn sync_visible_files(&mut self, visible: Range<usize>, cx: &mut Context<Self>) {
        if visible.is_empty() || self.visible_files.as_ref() == Some(&visible) {
            return;
        }
        self.visible_files = Some(visible.clone());
        let Some(provider) = self.thumbnail_provider.clone() else {
            return;
        };
        let Some(parent) = self.parent.upgrade() else {
            return;
        };
        let paths = parent.read_with(&*cx, |shell, _| {
            let snap = shell.session.snapshot();
            let files = snap.document.files;
            let total = files.len();
            let expanded =
                expand_visible_request_window(visible, total, FILE_NAV_VISIBLE_REQUEST_MARGIN);
            let mut requested = BTreeSet::new();
            if let Some(slice) = files.get(expanded) {
                for path in slice {
                    requested.insert(path.clone());
                }
            }
            let selected = if total == 0 {
                0
            } else {
                self.selected.min(total - 1)
            };
            let strip_window = compute_strip_window(total, selected);
            for path in strip_request_paths(files, &strip_window) {
                requested.insert(path);
            }
            requested.into_iter().collect::<Vec<_>>()
        });
        if paths.is_empty() {
            return;
        }
        self.thumbnail_generation = self.thumbnail_generation.wrapping_add(1);
        let generation = self.thumbnail_generation;
        provider.cancel_older_than(generation);
        provider.request_window(generation, paths);
    }

    /// Drop local thumbnail frames, pending poll task, and GPU RenderImage handles.
    pub(crate) fn clear_thumbnail_state(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.thumbnail_generation = self.thumbnail_generation.wrapping_add(1);
        self.poll_generation = self.poll_generation.wrapping_add(1);
        self.poll_task = None;
        self.visible_files = None;
        self.thumbnail_frames.clear();
        self.thumbnail_failures.clear();
        self.thumbnail_cache.clear_with(|old| {
            let _ = window.drop_image(old);
        });
        cx.notify();
    }

    fn render_list_range(
        &mut self,
        range: Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        self.sync_visible_files(range.clone(), cx);
        let actions = DialogActions::new(cx.weak_entity());
        let Some(parent) = self.parent.upgrade() else {
            return Vec::new();
        };
        let selected = self.selected;
        parent.read_with(&*cx, |shell, _| {
            let snap = shell.session.snapshot();
            let palette = ThemePalette::from_preference(snap.config.theme, shell.os_is_dark);
            let ui = &shell.ui_state;
            let tr = &shell.translator;
            let selected = if snap.document.files.is_empty() {
                0
            } else {
                selected.min(snap.document.files.len() - 1)
            };
            range
                .map(|idx| render_nav_list_row(&snap, ui, idx, selected, tr, &palette, &actions))
                .collect()
        })
    }

    fn render_grid_range(
        &mut self,
        range: Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let columns = self.grid_columns.max(1);
        let total = self.parent_file_count(cx);
        self.sync_visible_files(
            file_nav_visible_file_range(range.clone(), columns, total),
            cx,
        );
        let actions = DialogActions::new(cx.weak_entity());
        let Some(parent) = self.parent.upgrade() else {
            return Vec::new();
        };
        let selected = self.selected;
        parent.read_with(&*cx, |shell, _| {
            let snap = shell.session.snapshot();
            let palette = ThemePalette::from_preference(snap.config.theme, shell.os_is_dark);
            let ui = &shell.ui_state;
            let tr = &shell.translator;
            let total = snap.document.files.len();
            let selected = if total == 0 {
                0
            } else {
                selected.min(total - 1)
            };
            range
                .map(|row| {
                    let mut row_div = div()
                        .h(px(FILE_NAV_GRID_TILE_HEIGHT))
                        .w_full()
                        .flex()
                        .flex_row()
                        .gap_2();
                    for col in 0..columns {
                        let idx = row.saturating_mul(columns).saturating_add(col);
                        row_div = row_div.child(render_nav_grid_tile(
                            &snap, ui, idx, selected, tr, &palette, &actions,
                        ));
                    }
                    row_div.into_any_element()
                })
                .collect()
        })
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "strip/body builder forwards snapshot, translator, palette, viewport, window, actions, and two weak entity handles"
    )]
    fn render_strip_and_body(
        &mut self,
        snap: &ViewSnapshot<'_>,
        tr: &Translator,
        palette: &ThemePalette,
        view_w: f32,
        window: &mut Window,
        actions: &DialogActions<Self>,
        weak_list: WeakEntity<Self>,
        weak_grid: WeakEntity<Self>,
    ) -> (Option<AnyElement>, AnyElement) {
        let total = snap.document.files.len();
        let selected = if total == 0 {
            0
        } else {
            self.selected.min(total - 1)
        };
        let layout = strip_layout(view_w);
        let pool_attached = self.thumbnail_provider.is_some();
        let strip = render_file_navigator_strip(
            snap,
            selected,
            &self.thumbnail_frames,
            &self.thumbnail_failures,
            pool_attached,
            view_w,
            palette,
            &mut self.thumbnail_cache,
            window,
            actions,
        );
        let body = if total == 0 {
            div()
                .py_4()
                .text_sm()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("dialog-filenav-empty"))
                .into_any_element()
        } else {
            match self.view_mode {
                FileNavViewMode::List => {
                    uniform_list("rv-file-nav-list", total, move |range, _window, cx| {
                        let Some(view) = weak_list.upgrade() else {
                            return Vec::new();
                        };
                        view.update(cx, |view, cx| view.render_list_range(range, cx))
                    })
                    .track_scroll(&self.scroll_handle)
                    .h_full()
                    .w_full()
                    .into_any_element()
                }
                FileNavViewMode::Grid => {
                    let rows = file_nav_grid_row_count(total, self.grid_columns.max(1));
                    uniform_list("rv-file-nav-grid", rows, move |range, _window, cx| {
                        let Some(view) = weak_grid.upgrade() else {
                            return Vec::new();
                        };
                        view.update(cx, |view, cx| view.render_grid_range(range, cx))
                    })
                    .track_scroll(&self.scroll_handle)
                    .h_full()
                    .w_full()
                    .into_any_element()
                }
            }
        };
        let body_frame = div()
            .h(px(layout.max_body_height_px))
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(body)
            .into_any_element();
        (strip, body_frame)
    }
}

impl DialogActionHost for FileNavigatorView {
    fn handle_dialog_action(
        &mut self,
        action: UiAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            UiAction::SetFileNavView(mode) => self.apply_view_mode(mode, true, cx),
            UiAction::SelectFileNavIndex(index) => self.select_local(index, window, cx),
            other => {
                if let Some(parent) = self.parent.upgrade() {
                    parent.update(cx, |shell, parent_cx| {
                        shell.handle_ui_action(other, window, parent_cx);
                    });
                }
            }
        }
    }
}

pub(crate) fn apply_thumbnail_outcome(
    frames: &mut BTreeMap<PathBuf, ThumbnailFrame>,
    failures: &mut BTreeSet<PathBuf>,
    path: &std::path::Path,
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

impl Render for FileNavigatorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(parent) = self.parent.upgrade() else {
            return div().into_any_element();
        };
        let (view_w, _) = viewport_dims(window);
        self.grid_columns = file_nav_grid_columns(view_w);
        let actions = DialogActions::new(cx.weak_entity());
        let weak_list = cx.weak_entity();
        let weak_grid = cx.weak_entity();
        let view_mode = self.view_mode;
        let selected_raw = self.selected;
        parent.read_with(&*cx, |shell, _| {
            let snap = shell.session.snapshot();
            let palette = ThemePalette::from_preference(snap.config.theme, shell.os_is_dark);
            let tr = &shell.translator;
            let (header, footer) =
                build_header_footer(&snap, tr, &palette, view_mode, selected_raw, &actions);
            let (strip, body_frame) = self.render_strip_and_body(
                &snap, tr, &palette, view_w, window, &actions, weak_list, weak_grid,
            );
            let modal_w = (view_w - 24.0).clamp(320.0, 660.0);
            let mut card_el = card("rv-file-navigator-modal", modal_w, &palette)
                .max_h(px(540.0))
                .child(header);
            if let Some(strip_el) = strip {
                card_el = card_el.child(strip_el);
            }
            let modal = card_el.child(body_frame).child(footer);
            backdrop("rv-file-nav-backdrop", &palette, &actions, modal)
        })
    }
}
