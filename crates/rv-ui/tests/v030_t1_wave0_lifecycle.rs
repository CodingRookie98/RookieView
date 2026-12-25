// SPDX-License-Identifier: GPL-3.0-only
//! v0.3.0 T-1 Wave 0B (`U3`/`U4`/BL-062) structural headless contracts.
//!
//! GPUI windows cannot open in this headless suite, so these tests pin the render/lifecycle
//! architecture: virtualized `uniform_list` rows driven by WeakEntity-only closures, lazy
//! `Option<Entity<...>>` modal child views dropped on close, and local `cx.notify()` paths.

use gpui::Render;
use rv_ui::dialogs::{
    DialogActionHost, FileNavigatorView, MetaInfoModalView, SettingsModalView, UpdateModalView,
};

const FILE_NAV_VIEW: &str = include_str!("../src/dialogs/file_navigator_view.rs");
const FILE_NAV: &str = include_str!("../src/dialogs/file_navigator.rs");
const FILE_NAV_CHROME: &str = include_str!("../src/dialogs/file_navigator_chrome.rs");
const MODAL_CONTROLS: &str = include_str!("../src/dialogs/modal_controls.rs");
const SETTINGS_VIEW: &str = include_str!("../src/dialogs/settings_view.rs");
const META_INFO_VIEW: &str = include_str!("../src/dialogs/meta_info_view.rs");
const UPDATE_VIEW: &str = include_str!("../src/dialogs/update_view.rs");
const SHELL: &str = include_str!("../src/shell.rs");
const SHELL_MODALS: &str = include_str!("../src/shell_modals.rs");
const SHELL_UPDATE: &str = include_str!("../src/shell_update_runtime.rs");

fn assert_dialog_host<T: DialogActionHost>() {}
fn assert_render<T: Render>() {}

#[test]
fn file_navigator_uses_uniform_list_for_list_and_row_chunked_grid_without_static_row_cap() {
    assert!(FILE_NAV_VIEW.contains("uniform_list("));
    assert!(FILE_NAV_VIEW.contains("\"rv-file-nav-list\""));
    assert!(FILE_NAV_VIEW.contains("\"rv-file-nav-grid\""));
    assert!(
        FILE_NAV_VIEW.matches("uniform_list(").count() >= 2,
        "both List and Grid modes must render through uniform_list"
    );
    assert!(FILE_NAV_VIEW.contains("scroll_handle: UniformListScrollHandle"));
    assert!(FILE_NAV_VIEW.contains(".track_scroll(&self.scroll_handle)"));
    assert!(
        FILE_NAV_VIEW.contains("file_nav_grid_row_count(total, self.grid_columns.max(1))"),
        "Grid mode must be chunked into fixed-height uniform rows"
    );
    assert!(
        !FILE_NAV_VIEW.contains("compute_file_nav_window")
            && !FILE_NAV_VIEW.contains("FILE_NAV_WINDOW_LIST_SIZE"),
        "the live navigator must not slice to the legacy 40-row static window"
    );
    assert!(FILE_NAV.contains("FILE_NAV_LIST_ROW_HEIGHT"));
    assert!(FILE_NAV.contains("FILE_NAV_GRID_TILE_HEIGHT"));
}

#[test]
fn uniform_list_closures_capture_only_weak_entity_and_drive_visible_thumbnail_requests() {
    assert!(FILE_NAV_VIEW.contains("let weak_list = cx.weak_entity();"));
    assert!(FILE_NAV_VIEW.contains("let weak_grid = cx.weak_entity();"));
    assert!(FILE_NAV_VIEW.contains("let Some(view) = weak_list.upgrade()"));
    assert!(FILE_NAV_VIEW.contains("let Some(view) = weak_grid.upgrade()"));
    // Visible range collection is computed inside the child entity, never captured by value.
    assert!(FILE_NAV_VIEW.contains("self.sync_visible_files(range.clone(), cx)"));
    assert!(FILE_NAV_VIEW.contains("file_nav_visible_file_range(range.clone(), columns, total)"));
    assert!(FILE_NAV_VIEW.contains(
        "expand_visible_request_window(visible, total, FILE_NAV_VISIBLE_REQUEST_MARGIN)"
    ));
    assert!(FILE_NAV_VIEW.contains("provider.request_window(generation, paths)"));
    assert!(FILE_NAV.contains("FILE_NAV_VISIBLE_REQUEST_MARGIN: usize = 4"));
    assert!(FILE_NAV.contains("pub fn expand_visible_request_window"));
}

#[test]
fn heavy_modals_are_lazy_option_entity_children_with_local_notify_paths() {
    assert_dialog_host::<FileNavigatorView>();
    assert_dialog_host::<SettingsModalView>();
    assert_dialog_host::<MetaInfoModalView>();
    assert_dialog_host::<UpdateModalView>();
    assert_render::<FileNavigatorView>();
    assert_render::<SettingsModalView>();
    assert_render::<MetaInfoModalView>();
    assert_render::<UpdateModalView>();

    for field in [
        "file_navigator_modal: Option<Entity<FileNavigatorView>>",
        "settings_modal: Option<Entity<SettingsModalView>>",
        "meta_info_modal: Option<Entity<MetaInfoModalView>>",
        "update_modal: Option<Entity<UpdateModalView>>",
    ] {
        assert!(
            SHELL.contains(field),
            "ViewerShell missing lazy modal field {field}"
        );
    }
    assert!(SHELL_MODALS.contains("pub(super) fn sync_modal_views"));
    assert!(SHELL_MODALS.contains("cx.new(move |_| {"));
    assert!(SHELL_MODALS.contains("self.file_navigator_modal.take()"));
    assert!(SHELL_MODALS.contains("self.settings_modal = None"));
    assert!(SHELL_MODALS.contains("self.meta_info_modal = None"));
    assert!(SHELL_MODALS.contains("self.update_modal = None"));
    assert!(SHELL_MODALS.contains("view.clear_thumbnail_state(window, child_cx)"));
    assert!(include_str!("../src/shell_render.rs").contains("self.sync_modal_views(window, cx);"));

    // Each child renders with its own Context and calls cx.notify on the child entity.
    assert!(FILE_NAV_VIEW.contains("impl Render for FileNavigatorView"));
    assert!(FILE_NAV_VIEW.contains("pub(crate) fn clear_thumbnail_state"));
    assert!(FILE_NAV_VIEW.contains("self.thumbnail_frames.clear();"));
    assert!(FILE_NAV_VIEW.contains("self.thumbnail_cache"));
    assert!(FILE_NAV_VIEW.contains("self.poll_task = None;"));
    assert!(FILE_NAV_VIEW.contains("cx.notify();"));
    assert!(SETTINGS_VIEW.contains("impl Render for SettingsModalView"));
    assert!(
        SETTINGS_VIEW.contains("self.set_section(subsection, cx)")
            || SETTINGS_VIEW.contains("pub(crate) fn set_section")
    );
    assert!(
        SETTINGS_VIEW.contains("self.toggle_update_advanced(cx)")
            || SETTINGS_VIEW.contains("pub(crate) fn toggle_update_advanced")
    );
    assert!(META_INFO_VIEW.contains("impl Render for MetaInfoModalView"));
    assert!(META_INFO_VIEW.contains("sections: Vec<MetaSection>"));
    assert!(META_INFO_VIEW.contains("cx.notify();"));
    assert!(UPDATE_VIEW.contains("impl Render for UpdateModalView"));
    assert!(UPDATE_VIEW.contains("pub(crate) fn on_download_progress"));
    assert!(UPDATE_VIEW.contains("pub(crate) fn notify_update"));
    assert!(UPDATE_VIEW.contains("cx.notify();"));
    assert!(
        SHELL_UPDATE.contains("view.on_download_progress(downloaded_bytes, total_bytes, child_cx)")
    );
    assert!(SHELL_UPDATE.contains("view.notify_update(child_cx)"));
    assert!(MODAL_CONTROLS.contains("pub trait DialogActionHost"));
}

#[test]
fn navigator_chrome_and_modal_controls_route_actions_without_parent_context() {
    assert!(FILE_NAV_CHROME.contains("pub(crate) fn build_header_footer"));
    assert!(FILE_NAV_CHROME.contains("actions: &DialogActions<FileNavigatorView>"));
    assert!(MODAL_CONTROLS.contains("WeakEntity<C>"));
    assert!(MODAL_CONTROLS.contains("actions.dispatch"));
    assert!(!FILE_NAV_VIEW.contains("Context<ViewerShell>"));
    assert!(!SETTINGS_VIEW.contains("Context<ViewerShell>"));
    assert!(!META_INFO_VIEW.contains("Context<ViewerShell>"));
    assert!(!UPDATE_VIEW.contains("Context<ViewerShell>"));
}
