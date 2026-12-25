// SPDX-License-Identifier: GPL-3.0-only
//! Pure file-navigator layout helpers and legacy bounded-window math.
//!
//! Rendering lives in the lazy [`FileNavigatorView`](super::file_navigator_view::FileNavigatorView)
//! child entity, which uses `gpui::uniform_list` for both List and Grid (row-chunked) modes.

use std::ops::Range;
use std::path::Path;

use gpui::{AnyElement, MouseButton, MouseDownEvent, SharedString, div, prelude::*, px, rgb};
use rv_core::{Command, SortOrder, ViewSnapshot};

use super::modal_controls::{
    ButtonLayout, ButtonVariant, DialogActionHost, DialogActions, text_button,
};
use crate::dialogs::group_labels::PairedBadge;
use crate::i18n::Translator;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, UiAction};

/// Legacy bounded List window size kept for public helper compatibility.
///
/// The live `FileNavigatorView` no longer slices the list to this cap: it renders the full
/// document through `gpui::uniform_list` virtualization.
pub const FILE_NAV_WINDOW_LIST_SIZE: usize = 40;

/// Legacy bounded Grid tile window size kept for public helper compatibility.
pub const FILE_NAV_WINDOW_GRID_SIZE: usize = 24;

/// Extra file rows requested on each side of the uniform-list visible range.
pub const FILE_NAV_VISIBLE_REQUEST_MARGIN: usize = 4;
/// Fixed uniform row height for List mode.
pub const FILE_NAV_LIST_ROW_HEIGHT: f32 = 28.0;
/// Fixed uniform tile width for Grid rows.
pub const FILE_NAV_GRID_TILE_WIDTH: f32 = 140.0;
/// Fixed uniform tile/row height for Grid rows.
pub const FILE_NAV_GRID_TILE_HEIGHT: f32 = 84.0;

/// Logical sort columns surfaced in the file navigator header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Date,
    Size,
    Type,
}

/// Compute a bounded window range around `selected` so callers can slice a range in constant time.
pub fn compute_file_nav_window(
    total_len: usize,
    selected: usize,
    max_visible: usize,
) -> Range<usize> {
    if total_len == 0 || max_visible == 0 {
        return 0..0;
    }
    if total_len <= max_visible {
        return 0..total_len;
    }
    let clamped_selected = selected.min(total_len - 1);
    let half = max_visible / 2;
    let start = clamped_selected
        .saturating_sub(half)
        .min(total_len - max_visible);
    let end = (start + max_visible).min(total_len);
    start..end
}

/// Number of fixed-width tiles that fit in one Grid row for a logical viewport width.
pub fn file_nav_grid_columns(view_w: f32) -> usize {
    let view_w = if view_w.is_finite() {
        view_w.max(0.0)
    } else {
        1200.0
    };
    let modal_w = (view_w - 24.0).clamp(320.0, 660.0);
    let inner_w = (modal_w - 32.0).max(FILE_NAV_GRID_TILE_WIDTH);
    let gap = 8.0;
    (((inner_w + gap) / (FILE_NAV_GRID_TILE_WIDTH + gap)).floor() as usize).clamp(1, 6)
}

/// Number of chunked Grid rows for `total` files rendered at `columns` tiles per row.
pub fn file_nav_grid_row_count(total: usize, columns: usize) -> usize {
    if total == 0 || columns == 0 {
        0
    } else {
        total.div_ceil(columns)
    }
}

/// Convert a visible uniform-list Grid row range into the visible file-index range.
pub fn file_nav_visible_file_range(
    row_range: Range<usize>,
    columns: usize,
    total: usize,
) -> Range<usize> {
    if row_range.is_empty() || columns == 0 || total == 0 {
        return 0..0;
    }
    let start = row_range.start.saturating_mul(columns).min(total);
    let end = row_range.end.saturating_mul(columns).min(total);
    if start >= end { 0..0 } else { start..end }
}

/// Expand a visible file range by `margin` rows on both sides, clamped to `total`.
pub fn expand_visible_request_window(
    visible: Range<usize>,
    total: usize,
    margin: usize,
) -> Range<usize> {
    if visible.is_empty() || total == 0 {
        return 0..0;
    }
    let start = visible.start.min(total).saturating_sub(margin);
    let end = visible.end.min(total).saturating_add(margin).min(total);
    if start >= end { 0..0 } else { start..end }
}

/// Format a file path into a concise display filename for the navigator list/grid.
pub fn format_file_nav_item_label(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| path.display().to_string())
}

/// Whether `current` sort order corresponds to `column`.
pub fn is_sort_column_active(current: SortOrder, column: SortColumn) -> bool {
    matches!(
        (current, column),
        (SortOrder::NameAsc | SortOrder::NameDesc, SortColumn::Name)
            | (
                SortOrder::ModifiedAsc | SortOrder::ModifiedDesc,
                SortColumn::Date
            )
            | (SortOrder::SizeAsc | SortOrder::SizeDesc, SortColumn::Size)
            | (SortOrder::TypeAsc | SortOrder::TypeDesc, SortColumn::Type)
    )
}

/// Determine the next [`SortOrder`] when clicking `column` (toggles Asc/Desc when active).
pub fn next_sort_order_for_column(current: SortOrder, column: SortColumn) -> SortOrder {
    match column {
        SortColumn::Name => match current {
            SortOrder::NameAsc => SortOrder::NameDesc,
            _ => SortOrder::NameAsc,
        },
        SortColumn::Date => match current {
            SortOrder::ModifiedDesc => SortOrder::ModifiedAsc,
            _ => SortOrder::ModifiedDesc,
        },
        SortColumn::Size => match current {
            SortOrder::SizeAsc => SortOrder::SizeDesc,
            _ => SortOrder::SizeAsc,
        },
        SortColumn::Type => match current {
            SortOrder::TypeAsc => SortOrder::TypeDesc,
            _ => SortOrder::TypeAsc,
        },
    }
}

/// Language-independent paired-file badge for one navigator row when grouping is enabled.
pub(crate) fn paired_badge_for_row(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    path: &Path,
    tr: &Translator,
) -> Option<PairedBadge> {
    if snap.config.group_paired_files {
        ui.paired_index
            .badge_for_path_with_preference(path, snap.config.grouping_preference, tr)
    } else {
        None
    }
}

/// Render one fixed-height List row for uniform-list virtualization.
pub(crate) fn render_nav_list_row<C: DialogActionHost>(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    idx: usize,
    selected: usize,
    tr: &Translator,
    palette: &ThemePalette,
    actions: &DialogActions<C>,
) -> AnyElement {
    let Some(path) = snap.document.files.get(idx) else {
        return div()
            .h(px(FILE_NAV_LIST_ROW_HEIGHT))
            .w_full()
            .into_any_element();
    };
    let is_selected = idx == selected;
    let is_current = snap.document.current_index == Some(idx);
    let bg = if is_selected {
        rgb(palette.btn_active_bg)
    } else if is_current {
        rgb(palette.row_alt_bg)
    } else {
        rgb(palette.row_bg)
    };
    let text_color = if is_selected {
        rgb(palette.btn_active_text)
    } else {
        rgb(palette.text_primary)
    };
    let badge_color = if is_selected {
        rgb(palette.btn_active_text)
    } else {
        rgb(palette.accent_text)
    };
    let label_text: SharedString =
        format!("{}. {}", idx + 1, format_file_nav_item_label(path)).into();
    let row_id: SharedString = format!("rv-nav-row-{idx}").into();
    let badge = paired_badge_for_row(snap, ui, path, tr);
    let mut main_col = div()
        .flex()
        .flex_col()
        .gap(px(1.0))
        .flex_1()
        .min_w_0()
        .child(
            div()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(label_text),
        );
    if let Some(badge) = badge {
        main_col = main_col.child(
            div()
                .text_xs()
                .text_color(badge_color)
                .child(SharedString::from(badge.label)),
        );
        if let Some(note) = badge.sidecar_note {
            main_col = main_col.child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(SharedString::from(note)),
            );
        }
    }
    let click_actions = actions.clone();
    let mut row = div()
        .id(row_id)
        .h(px(FILE_NAV_LIST_ROW_HEIGHT))
        .w_full()
        .px_2()
        .rounded_sm()
        .bg(bg)
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .text_xs()
        .text_color(text_color)
        .cursor_pointer()
        .overflow_hidden()
        .on_mouse_down(
            MouseButton::Left,
            move |event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                click_actions.dispatch(UiAction::SelectFileNavIndex(idx), window, cx);
                if event.click_count >= 2 {
                    click_actions.dispatch(UiAction::ConfirmFileNavJump, window, cx);
                }
            },
        )
        .child(main_col);
    if is_current {
        row = row.child(
            div()
                .text_xs()
                .text_color(badge_color)
                .child(tr.t("dialog-filenav-current")),
        );
    }
    row.into_any_element()
}

/// Render one fixed-height Grid tile for a chunked uniform-list row.
pub(crate) fn render_nav_grid_tile<C: DialogActionHost>(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    idx: usize,
    selected: usize,
    tr: &Translator,
    palette: &ThemePalette,
    actions: &DialogActions<C>,
) -> AnyElement {
    let Some(path) = snap.document.files.get(idx) else {
        return div()
            .w(px(FILE_NAV_GRID_TILE_WIDTH))
            .h(px(FILE_NAV_GRID_TILE_HEIGHT))
            .flex_none()
            .into_any_element();
    };
    let is_selected = idx == selected;
    let bg = if is_selected {
        rgb(palette.btn_active_bg)
    } else {
        rgb(palette.row_alt_bg)
    };
    let border = if is_selected {
        rgb(palette.btn_active_border)
    } else {
        rgb(palette.surface_border)
    };
    let text_color = if is_selected {
        rgb(palette.btn_active_text)
    } else {
        rgb(palette.text_primary)
    };
    let index_color = if is_selected {
        rgb(palette.btn_active_text)
    } else {
        rgb(palette.accent_text)
    };
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_uppercase)
        .unwrap_or_else(|| "IMG".to_owned());
    let index_badge: SharedString = format!("#{} · {ext}", idx + 1).into();
    let name_label: SharedString = format_file_nav_item_label(path).into();
    let tile_id: SharedString = format!("rv-nav-tile-{idx}").into();
    let badge = paired_badge_for_row(snap, ui, path, tr);
    let click_actions = actions.clone();
    let mut tile = div()
        .id(tile_id)
        .w(px(FILE_NAV_GRID_TILE_WIDTH))
        .h(px(FILE_NAV_GRID_TILE_HEIGHT))
        .flex_none()
        .px_2()
        .py_2()
        .rounded_sm()
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .flex_col()
        .gap_1()
        .text_xs()
        .text_color(text_color)
        .cursor_pointer()
        .overflow_hidden()
        .on_mouse_down(
            MouseButton::Left,
            move |event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                click_actions.dispatch(UiAction::SelectFileNavIndex(idx), window, cx);
                if event.click_count >= 2 {
                    click_actions.dispatch(UiAction::ConfirmFileNavJump, window, cx);
                }
            },
        )
        .child(div().text_color(index_color).child(index_badge))
        .child(
            div()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(name_label),
        );
    if let Some(badge) = badge {
        let badge_color = if is_selected {
            rgb(palette.btn_active_text)
        } else {
            rgb(palette.accent_text)
        };
        tile = tile.child(
            div()
                .text_xs()
                .whitespace_normal()
                .text_color(badge_color)
                .child(SharedString::from(badge.label)),
        );
        if let Some(note) = badge.sidecar_note {
            tile = tile.child(
                div()
                    .text_xs()
                    .whitespace_normal()
                    .text_color(rgb(palette.text_muted))
                    .child(SharedString::from(note)),
            );
        }
    }
    tile.into_any_element()
}

/// Render a sort header button dispatching the next [`SortOrder`] for `column`.
pub(crate) fn render_nav_sort_button<C: DialogActionHost>(
    id: &'static str,
    label: impl Into<SharedString>,
    column: SortColumn,
    current_sort: SortOrder,
    palette: &ThemePalette,
    actions: &DialogActions<C>,
) -> AnyElement {
    let active = is_sort_column_active(current_sort, column);
    let next_sort = next_sort_order_for_column(current_sort, column);
    text_button(
        id,
        label,
        ButtonVariant::from_active(active),
        ButtonLayout::Compact,
        palette,
        UiAction::Dispatch(Command::SetSortOrder(next_sort)),
        actions,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_rows_chunk_tiles_and_cover_the_full_document() {
        assert_eq!(file_nav_grid_row_count(0, 4), 0);
        assert_eq!(file_nav_grid_row_count(9, 4), 3);
        assert_eq!(file_nav_grid_row_count(5000, 4), 1250);
        assert_eq!(file_nav_grid_row_count(5, 0), 0);
        let cols = file_nav_grid_columns(2400.0);
        assert_eq!(cols, 4);
        assert!(file_nav_grid_columns(360.0) >= 2);
        assert_eq!(file_nav_grid_columns(f32::NAN), 4);
        let total_rows = file_nav_grid_row_count(5000, cols);
        assert_eq!(
            file_nav_visible_file_range(1249..1250, cols, 5000),
            4996..5000
        );
        assert_eq!(
            file_nav_visible_file_range(0..total_rows.min(1), cols, 5000),
            0..4
        );
        assert_eq!(file_nav_visible_file_range(10..10, cols, 5000), 0..0);
    }

    #[test]
    fn visible_request_window_expands_by_margin_and_clamps() {
        assert_eq!(expand_visible_request_window(10..14, 100, 4), 6..18);
        assert_eq!(expand_visible_request_window(0..3, 100, 4), 0..7);
        assert_eq!(expand_visible_request_window(96..100, 100, 4), 92..100);
        assert_eq!(expand_visible_request_window(0..0, 100, 4), 0..0);
        assert_eq!(expand_visible_request_window(20..30, 0, 4), 0..0);
    }

    #[test]
    fn legacy_window_helper_still_bounds_strip_windows() {
        assert_eq!(compute_file_nav_window(0, 0, 40), 0..0);
        assert_eq!(compute_file_nav_window(12, 5, 40), 0..12);
        assert_eq!(compute_file_nav_window(500, 250, 8), 246..254);
    }
}
