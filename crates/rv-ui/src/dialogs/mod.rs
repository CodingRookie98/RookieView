// SPDX-License-Identifier: GPL-3.0-only
//! Modal dialogs (`Enter` file navigator, `About`, `Settings`, `Update`, `What's New`)
//! and top-bar utility panels (`Bookmarks`, `CopyToFolder`).

mod about;
pub mod archive_password;
mod bookmarks;
mod delete_confirm;
mod file_navigator;
mod file_navigator_chrome;
pub mod file_navigator_strip;
pub mod file_navigator_view;
pub mod group_labels;
pub mod meta_info;
pub mod meta_info_view;
mod modal_controls;
mod photo_folders;
mod rename;
mod settings;
pub mod settings_view;
mod update;
pub mod update_view;

use gpui::{AnyElement, Context, Entity, IntoElement, Window};
use rv_core::ViewSnapshot;

use crate::i18n::Translator;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, UiModalKind};

pub use about::{
    format_about_author_localized, format_about_version, format_about_version_localized,
};
pub use archive_password::{
    archive_password_title_key, format_archive_password_title, render_archive_password_modal,
};
pub use bookmarks::{bookmark_display_name, render_bookmarks_panel};
pub use file_navigator::{
    FILE_NAV_WINDOW_GRID_SIZE, FILE_NAV_WINDOW_LIST_SIZE, SortColumn, compute_file_nav_window,
    format_file_nav_item_label, is_sort_column_active, next_sort_order_for_column,
};
pub use file_navigator_strip::{
    FILE_NAV_STRIP_REQUEST_MARGIN, FILE_NAV_STRIP_WINDOW_SIZE, STRIP_NARROW_WIDTH_PX, StripLayout,
    StripTileStatus, StripTileStyle, ThumbnailRenderCache, compute_strip_window,
    fit_thumbnail_dimensions, should_continue_thumbnail_poll, strip_layout, strip_request_paths,
    strip_request_range, strip_tile_status, strip_tile_status_with_failure, strip_tile_style,
    strip_tile_style_with_failure,
};
pub use file_navigator_view::FileNavigatorView;
pub use group_labels::{
    PairedBadge, PairedIndex, companions_with_fallback, linked_companions_for_path,
    linked_operation_file_names, paired_badge_for_path, paired_badge_label, scan_paired_candidates,
    scan_paired_dirs,
};
pub use meta_info::{
    META_SECTION_EXIF, META_SECTION_FILE, META_SECTION_IMAGE, META_SECTION_NOTES, MetaRow,
    MetaSection, build_meta_information, format_file_size_human, format_meta_color_summary,
    format_meta_gain_map, format_meta_icc_mode, format_meta_information_clipboard_text,
    format_meta_nits, format_meta_pixel_format, format_unix_utc, map_coordinates, meta_modal_size,
    meta_path_for_log, render_meta_info_modal,
};
pub use meta_info_view::MetaInfoModalView;
pub use modal_controls::DialogActionHost;
pub use photo_folders::{
    MAX_PHOTO_FOLDER_SLOTS, format_photo_folder_name, photo_folder_slot_number,
    render_photo_folders_panel, valid_photo_folder_slots,
};
pub use rename::{format_rename_validation_error, render_rename_modal};
pub use settings::{
    RESERVED_SETTINGS_SLOTS, SETTINGS_SECTIONS, SettingsSectionSpec, mode_after_toggle,
    render_settings_modal,
};
pub use settings_view::SettingsModalView;
pub use update::{
    WHATS_NEW_BODY_MAX_HEIGHT, WHATS_NEW_CHROME_RESERVED, WHATS_NEW_VIEWPORT_MARGIN,
    WhatsNewModalMetrics, download_percent_label, format_bytes_human, localized_note_groups,
    preferred_update_asset, render_update_dialog, render_whats_new_modal, whats_new_modal_metrics,
};
pub use update_view::UpdateModalView;

/// Borrowed lazy child entities for the four heavy modal dialogs.
#[derive(Clone, Copy, Default)]
pub struct ActiveModalViews<'a> {
    pub file_navigator: Option<&'a Entity<FileNavigatorView>>,
    pub settings: Option<&'a Entity<SettingsModalView>>,
    pub meta_info: Option<&'a Entity<MetaInfoModalView>>,
    pub update: Option<&'a Entity<UpdateModalView>>,
}

/// Render the currently active modal dialog, if open.
#[expect(
    clippy::too_many_arguments,
    reason = "modal dispatcher forwards snapshot, ui state, lazy child views, version, viewport, translator, palette, window, and context"
)]
pub fn render_active_modal(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    views: ActiveModalViews<'_>,
    version: &str,
    view_w: f32,
    view_h: f32,
    tr: &Translator,
    palette: &ThemePalette,
    window: &mut Window,
    cx: &mut Context<ViewerShell>,
) -> Option<AnyElement> {
    let _ = (window, snap);
    match ui.active_modal {
        UiModalKind::None => None,
        UiModalKind::FileNavigator => views
            .file_navigator
            .map(|view| view.clone().into_any_element()),
        UiModalKind::About => Some(about::render_about_modal(
            snap, version, view_w, tr, palette, cx,
        )),
        UiModalKind::Settings => views.settings.map(|view| view.clone().into_any_element()),
        UiModalKind::Update => views.update.map(|view| view.clone().into_any_element()),
        UiModalKind::WhatsNew => Some(update::render_whats_new_modal(
            ui, view_w, view_h, tr, palette, cx,
        )),
        UiModalKind::DeleteConfirm => {
            delete_confirm::render_delete_confirm_modal(snap, ui, view_w, view_h, tr, palette, cx)
        }
        UiModalKind::MetaInformation => views.meta_info.map(|view| view.clone().into_any_element()),
        UiModalKind::Rename => {
            rename::render_rename_modal(snap, ui, view_w, view_h, tr, palette, cx)
        }
        UiModalKind::ArchivePassword => archive_password::render_archive_password_modal(
            snap, ui, view_w, view_h, tr, palette, cx,
        ),
    }
}
