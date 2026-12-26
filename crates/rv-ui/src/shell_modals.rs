// SPDX-License-Identifier: GPL-3.0-only
//! Lazy modal child-entity lifecycle for [`ViewerShell`] (`U4`).
//!
//! Heavy modals (`FileNavigator`, `Settings`, `MetaInformation`, `Update`) are created on
//! demand as `Option<Entity<...>>` child views and dropped when closed, releasing their local
//! selection, scroll handles, thumbnail caches, and poll tasks.

use super::*;
use crate::dialogs::{
    ActiveModalViews, FileNavigatorView, MetaInfoModalView, SettingsModalView, UpdateModalView,
};

impl ViewerShell {
    /// Create the active heavy modal entity on first use and drop inactive ones.
    pub(super) fn sync_modal_views(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.ui_state.active_modal;
        if active != UiModalKind::FileNavigator
            && let Some(view) = self.file_navigator_modal.take()
        {
            view.update(cx, |view, child_cx| {
                view.clear_thumbnail_state(window, child_cx);
            });
            self.clear_host_thumbnail_state();
        }
        if active != UiModalKind::Settings {
            self.settings_modal = None;
        }
        if active != UiModalKind::MetaInformation {
            self.meta_info_modal = None;
        }
        if active != UiModalKind::Update {
            self.update_modal = None;
        }

        match active {
            UiModalKind::FileNavigator => {
                if self.file_navigator_modal.is_none() {
                    let parent = cx.weak_entity();
                    let provider = self.media.thumbnail_pool.clone();
                    let view_mode = self.ui_state.file_nav_view;
                    let selected = self.ui_state.file_nav_selected;
                    let initial_generation = self.media_jobs.thumbnail_generation;
                    let initial_poll_generation = self.media_jobs.thumbnail_poll_generation;
                    let view = cx.new(move |_| {
                        FileNavigatorView::new(
                            parent,
                            provider,
                            view_mode,
                            selected,
                            initial_generation,
                            initial_poll_generation,
                        )
                    });
                    self.file_navigator_modal = Some(view);
                    self.refresh_thumbnail_strip(window, cx);
                } else if let Some(view) = self.file_navigator_modal.as_ref() {
                    view.update(cx, |_, child_cx| child_cx.notify());
                }
            }
            UiModalKind::Settings => {
                if self.settings_modal.is_none() {
                    let parent = cx.weak_entity();
                    let section = self.ui_state.settings_section;
                    let show_update_advanced = self.ui_state.show_update_advanced;
                    let view = cx.new(move |_| {
                        SettingsModalView::new(parent, section, show_update_advanced)
                    });
                    self.settings_modal = Some(view);
                } else if let Some(view) = self.settings_modal.as_ref() {
                    view.update(cx, |_, child_cx| child_cx.notify());
                }
            }
            UiModalKind::MetaInformation => {
                if self.meta_info_modal.is_none() {
                    let parent = cx.weak_entity();
                    let (sections, map_coords) = {
                        let snap = self.session.snapshot();
                        (
                            crate::dialogs::build_meta_information(&snap, &self.translator),
                            snap.document
                                .metadata
                                .and_then(crate::dialogs::map_coordinates),
                        )
                    };
                    let view =
                        cx.new(move |_| MetaInfoModalView::new(parent, sections, map_coords));
                    self.meta_info_modal = Some(view);
                } else if let Some(view) = self.meta_info_modal.as_ref() {
                    view.update(cx, |_, child_cx| child_cx.notify());
                }
            }
            UiModalKind::Update => {
                if self.update_modal.is_none() {
                    let parent = cx.weak_entity();
                    let view = cx.new(move |_| UpdateModalView::new(parent));
                    self.update_modal = Some(view);
                } else if let Some(view) = self.update_modal.as_ref() {
                    view.update(cx, |_, child_cx| child_cx.notify());
                }
            }
            _ => {}
        }
    }

    /// Borrow handles to the currently mounted heavy modal child entities.
    pub(super) fn active_modal_views(&self) -> ActiveModalViews<'_> {
        ActiveModalViews {
            file_navigator: self.file_navigator_modal.as_ref(),
            settings: self.settings_modal.as_ref(),
            meta_info: self.meta_info_modal.as_ref(),
            update: self.update_modal.as_ref(),
        }
    }
}
