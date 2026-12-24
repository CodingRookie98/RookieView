// SPDX-License-Identifier: GPL-3.0-only
//! Modal dialogs (`Enter` file navigator, `About`, `Settings`, `Update`, `What's New`)
//! and top-bar utility panels (`Bookmarks`, `CopyToFolder`).

mod about;
mod bookmarks;
mod delete_confirm;
mod file_navigator;
pub mod file_navigator_strip;
pub mod group_labels;
pub mod meta_info;
mod photo_folders;
mod settings;
mod update;

use gpui::{AnyElement, Context, Window};
use rv_core::ViewSnapshot;

use crate::i18n::Translator;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, UiModalKind};

pub use about::{
    format_about_author_localized, format_about_version, format_about_version_localized,
};
pub use bookmarks::{bookmark_display_name, render_bookmarks_panel};
pub use file_navigator::{
    FILE_NAV_WINDOW_GRID_SIZE, FILE_NAV_WINDOW_LIST_SIZE, SortColumn, compute_file_nav_window,
    format_file_nav_item_label, is_sort_column_active, next_sort_order_for_column,
};
pub use file_navigator_strip::{
    FILE_NAV_STRIP_REQUEST_MARGIN, FILE_NAV_STRIP_WINDOW_SIZE, STRIP_NARROW_WIDTH_PX, StripLayout,
    StripTileStatus, StripTileStyle, ThumbnailRenderCache, compute_strip_window,
    fit_thumbnail_dimensions, render_file_navigator_strip, should_continue_thumbnail_poll,
    strip_layout, strip_request_paths, strip_request_range, strip_tile_status,
    strip_tile_status_with_failure, strip_tile_style, strip_tile_style_with_failure,
};
pub use group_labels::{
    PairedBadge, PairedIndex, companions_with_fallback, linked_companions_for_path,
    linked_operation_file_names, paired_badge_for_path, paired_badge_label, scan_paired_candidates,
    scan_paired_dirs,
};
pub use meta_info::{
    META_SECTION_EXIF, META_SECTION_FILE, META_SECTION_IMAGE, META_SECTION_NOTES, MetaRow,
    MetaSection, build_meta_information, format_file_size_human,
    format_meta_information_clipboard_text, format_unix_utc, map_coordinates, meta_modal_size,
    meta_path_for_log, render_meta_info_modal,
};
pub use photo_folders::{
    MAX_PHOTO_FOLDER_SLOTS, format_photo_folder_name, photo_folder_slot_number,
    render_photo_folders_panel, valid_photo_folder_slots,
};
pub use settings::{
    RESERVED_SETTINGS_SLOTS, SETTINGS_SECTIONS, SettingsSectionSpec, mode_after_toggle,
    render_settings_modal,
};
pub use update::{
    EMBEDDED_RELEASE_NOTES_JSON, download_percent_label, embedded_release_notes,
    format_bytes_human, localized_note_groups, parse_update_notes_json, preferred_update_asset,
    render_update_dialog, render_whats_new_modal,
};

/// Render the currently active modal dialog, if open.
#[expect(
    clippy::too_many_arguments,
    reason = "modal dispatcher forwards snapshot, ui state, version, viewport, translator, palette, thumbnail cache, window, and context"
)]
pub fn render_active_modal(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    version: &str,
    view_w: f32,
    view_h: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cache: &mut ThumbnailRenderCache,
    window: &mut Window,
    cx: &mut Context<ViewerShell>,
) -> Option<AnyElement> {
    match ui.active_modal {
        UiModalKind::None => None,
        UiModalKind::FileNavigator => Some(file_navigator::render_file_navigator_modal(
            snap, ui, view_w, tr, palette, cache, window, cx,
        )),
        UiModalKind::About => Some(about::render_about_modal(
            snap, version, view_w, tr, palette, cx,
        )),
        UiModalKind::Settings => Some(settings::render_settings_modal(
            snap, ui, view_w, view_h, tr, palette, cx,
        )),
        UiModalKind::Update => Some(update::render_update_dialog(
            snap, ui, view_w, tr, palette, cx,
        )),
        UiModalKind::WhatsNew => Some(update::render_whats_new_modal(ui, view_w, tr, palette, cx)),
        UiModalKind::DeleteConfirm => {
            delete_confirm::render_delete_confirm_modal(snap, ui, view_w, view_h, tr, palette, cx)
        }
        UiModalKind::MetaInformation => Some(meta_info::render_meta_info_modal(
            snap, view_w, view_h, tr, palette, cx,
        )),
    }
}
