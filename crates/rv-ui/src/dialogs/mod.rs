// SPDX-License-Identifier: GPL-3.0-only
//! Modal dialogs (`Enter` file navigator, `About`) and top-bar utility panels (`Bookmarks`,
//! `CopyToFolder`).

mod about;
mod bookmarks;
mod file_navigator;
mod photo_folders;

use gpui::{AnyElement, Context};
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
pub use photo_folders::{
    MAX_PHOTO_FOLDER_SLOTS, format_photo_folder_name, photo_folder_slot_number,
    render_photo_folders_panel, valid_photo_folder_slots,
};

/// Render the currently active modal dialog (`FileNavigator` / `About`), if open.
pub fn render_active_modal(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    version: &str,
    view_w: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> Option<AnyElement> {
    match ui.active_modal {
        UiModalKind::None => None,
        UiModalKind::FileNavigator => Some(file_navigator::render_file_navigator_modal(
            snap, ui, view_w, tr, palette, cx,
        )),
        UiModalKind::About => Some(about::render_about_modal(
            snap, version, view_w, tr, palette, cx,
        )),
    }
}
