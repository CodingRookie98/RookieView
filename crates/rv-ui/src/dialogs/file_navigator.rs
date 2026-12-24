// SPDX-License-Identifier: GPL-3.0-only
//! `Enter` file navigator modal with List/Grid toggle, sorting, and windowed slicing.

use std::ops::Range;
use std::path::Path;

use fluent_bundle::FluentValue;
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, MouseDownEvent, SharedString, Window, div,
    prelude::*, px, rgb, rgba,
};
use rv_core::{Command, SortOrder, ViewSnapshot};

use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{FileNavViewMode, ShellUiState, UiAction};

use super::file_navigator_strip::{
    ThumbnailRenderCache, render_file_navigator_strip, strip_layout,
};

/// Maximum number of file rows rendered at once in List view.
pub const FILE_NAV_WINDOW_LIST_SIZE: usize = 40;

/// Maximum number of file tiles rendered at once in Grid view.
pub const FILE_NAV_WINDOW_GRID_SIZE: usize = 24;

/// Logical sort columns surfaced in the file navigator header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Date,
    Size,
    Type,
}

/// Compute a bounded window range around `selected` so large folders render in constant time.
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

fn action_button(
    id: &'static str,
    label: impl Into<SharedString>,
    active: bool,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let bg = if active {
        rgb(palette.btn_active_bg)
    } else {
        rgb(palette.btn_bg)
    };
    let border = if active {
        rgb(palette.btn_active_border)
    } else {
        rgb(palette.btn_border)
    };
    let text_color = if active {
        rgb(palette.btn_active_text)
    } else {
        rgb(palette.btn_text)
    };
    div()
        .id(id)
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_xs()
        .text_color(text_color)
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(label.into())
        .into_any_element()
}

fn icon_action_button(
    id: &'static str,
    glyph: UiIcon,
    active: bool,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let bg = if active {
        palette.btn_active_bg
    } else {
        palette.btn_bg
    };
    let border = if active {
        palette.btn_active_border
    } else {
        palette.btn_border
    };
    let hover_bg = if active {
        palette.btn_active_hover
    } else {
        palette.btn_hover
    };
    let text_color = if active {
        palette.btn_active_text
    } else {
        palette.btn_text
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(border))
        .text_color(rgb(text_color))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(hover_bg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(icon(glyph, 12.0, text_color))
        .into_any_element()
}

fn render_sort_button(
    id: &'static str,
    label: impl Into<SharedString>,
    column: SortColumn,
    current_sort: SortOrder,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let active = is_sort_column_active(current_sort, column);
    let next_sort = next_sort_order_for_column(current_sort, column);
    action_button(
        id,
        label,
        active,
        palette,
        UiAction::Dispatch(Command::SetSortOrder(next_sort)),
        cx,
    )
}

fn render_list_items(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    window_range: Range<usize>,
    selected: usize,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let mut list = div().flex().flex_col().gap_1().w_full();
    let current_badge = tr.t("dialog-filenav-current");
    for idx in window_range {
        let Some(path) = snap.files.get(idx) else {
            continue;
        };
        let is_selected = idx == selected;
        let is_current = snap.current_index == Some(idx);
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

        let badge = if snap.group_paired_files {
            ui.paired_index.badge_for_path(path, tr)
        } else {
            None
        };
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
            let badge_color = if is_selected {
                rgb(palette.btn_active_text)
            } else {
                rgb(palette.accent_text)
            };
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

        let mut row = div()
            .id(row_id)
            .w_full()
            .px_2()
            .py_1()
            .rounded_sm()
            .bg(bg)
            .flex()
            .flex_row()
            .justify_between()
            .items_center()
            .text_xs()
            .text_color(text_color)
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.handle_ui_action(UiAction::SelectFileNavIndex(idx), window, cx);
                    if event.click_count >= 2 {
                        this.handle_ui_action(UiAction::ConfirmFileNavJump, window, cx);
                    }
                }),
            )
            .child(main_col);

        if is_current {
            row = row.child(
                div()
                    .text_xs()
                    .text_color(badge_color)
                    .child(current_badge.clone()),
            );
        }

        list = list.child(row);
    }
    list.into_any_element()
}

fn render_grid_items(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    window_range: Range<usize>,
    selected: usize,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let mut grid = div().flex().flex_row().flex_wrap().gap_2().w_full();
    for idx in window_range {
        let Some(path) = snap.files.get(idx) else {
            continue;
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
        let badge = if snap.group_paired_files {
            ui.paired_index.badge_for_path(path, tr)
        } else {
            None
        };

        let mut tile = div()
            .id(tile_id)
            .w(px(140.0))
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
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.handle_ui_action(UiAction::SelectFileNavIndex(idx), window, cx);
                    if event.click_count >= 2 {
                        this.handle_ui_action(UiAction::ConfirmFileNavJump, window, cx);
                    }
                }),
            )
            .child(div().text_color(index_color).child(index_badge))
            .child(name_label);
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

        grid = grid.child(tile);
    }
    grid.into_any_element()
}

/// Render the `Enter` file navigator modal dialog.
#[expect(
    clippy::too_many_arguments,
    reason = "file navigator render forwards snapshot, ui state, viewport, translator, palette, thumbnail cache, window, and context"
)]
pub fn render_file_navigator_modal(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    view_w: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cache: &mut ThumbnailRenderCache,
    window: &mut Window,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let modal_w = (view_w - 24.0).clamp(320.0, 660.0);
    let total = snap.files.len();
    let selected = if total == 0 {
        0
    } else {
        ui.file_nav_selected.min(total - 1)
    };
    let max_visible = match ui.file_nav_view {
        FileNavViewMode::List => FILE_NAV_WINDOW_LIST_SIZE,
        FileNavViewMode::Grid => FILE_NAV_WINDOW_GRID_SIZE,
    };
    let window_range = compute_file_nav_window(total, selected, max_visible);
    let layout = strip_layout(view_w);

    let count_text: SharedString = if total == 0 {
        tr.t("dialog-filenav-count-empty").into()
    } else {
        tr.t_args(
            "dialog-filenav-count",
            &[
                ("current", FluentValue::from((selected + 1).to_string())),
                ("total", FluentValue::from(total.to_string())),
            ],
        )
        .into()
    };

    let header = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .justify_between()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr.t("dialog-filenav-title")),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(palette.text_muted))
                        .child(count_text),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(action_button(
                    "rv-nav-view-list",
                    tr.t("dialog-filenav-list"),
                    ui.file_nav_view == FileNavViewMode::List,
                    palette,
                    UiAction::SetFileNavView(FileNavViewMode::List),
                    cx,
                ))
                .child(action_button(
                    "rv-nav-view-grid",
                    tr.t("dialog-filenav-grid"),
                    ui.file_nav_view == FileNavViewMode::Grid,
                    palette,
                    UiAction::SetFileNavView(FileNavViewMode::Grid),
                    cx,
                ))
                .child(render_sort_button(
                    "rv-nav-sort-name",
                    tr.t("dialog-filenav-sort-name"),
                    SortColumn::Name,
                    snap.sort_order,
                    palette,
                    cx,
                ))
                .child(render_sort_button(
                    "rv-nav-sort-date",
                    tr.t("dialog-filenav-sort-date"),
                    SortColumn::Date,
                    snap.sort_order,
                    palette,
                    cx,
                ))
                .child(render_sort_button(
                    "rv-nav-sort-size",
                    tr.t("dialog-filenav-sort-size"),
                    SortColumn::Size,
                    snap.sort_order,
                    palette,
                    cx,
                ))
                .child(render_sort_button(
                    "rv-nav-sort-type",
                    tr.t("dialog-filenav-sort-type"),
                    SortColumn::Type,
                    snap.sort_order,
                    palette,
                    cx,
                ))
                .child(icon_action_button(
                    "rv-nav-close",
                    UiIcon::X,
                    false,
                    palette,
                    UiAction::CloseModal,
                    cx,
                )),
        );

    let body = if total == 0 {
        div()
            .py_4()
            .text_sm()
            .text_color(rgb(palette.text_muted))
            .child(tr.t("dialog-filenav-empty"))
            .into_any_element()
    } else {
        match ui.file_nav_view {
            FileNavViewMode::List => {
                render_list_items(snap, ui, window_range.clone(), selected, tr, palette, cx)
            }
            FileNavViewMode::Grid => {
                render_grid_items(snap, ui, window_range.clone(), selected, tr, palette, cx)
            }
        }
    };

    let selected_path_text: SharedString = snap
        .files
        .get(selected)
        .map(|p| p.display().to_string())
        .unwrap_or_default()
        .into();

    let range_note: SharedString = if total > window_range.len() {
        tr.t_args(
            "dialog-filenav-showing",
            &[
                (
                    "start",
                    FluentValue::from((window_range.start + 1).to_string()),
                ),
                ("end", FluentValue::from(window_range.end.to_string())),
                ("total", FluentValue::from(total.to_string())),
            ],
        )
        .into()
    } else {
        "".into()
    };

    let footer = div()
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(palette.text_muted))
                        .child(selected_path_text),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(palette.text_muted))
                        .child(range_note),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap_2()
                .child(action_button(
                    "rv-nav-cancel",
                    tr.t("dialog-cancel"),
                    false,
                    palette,
                    UiAction::CloseModal,
                    cx,
                ))
                .child(action_button(
                    "rv-nav-open",
                    tr.t("dialog-open"),
                    true,
                    palette,
                    UiAction::ConfirmFileNavJump,
                    cx,
                )),
        );

    div()
        .id("rv-file-nav-backdrop")
        .occlude()
        .absolute()
        .inset_0()
        .bg(rgba(palette.modal_backdrop_rgba))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|this, _, window, cx| {
            this.handle_ui_action(UiAction::CloseModal, window, cx);
        }))
        .child(
            div()
                .id("rv-file-navigator-modal")
                .occlude()
                .w(px(modal_w))
                .max_h(px(540.0))
                .bg(rgb(palette.surface_elevated_bg))
                .border_1()
                .border_color(rgb(palette.surface_border))
                .rounded_lg()
                .p_4()
                .flex()
                .flex_col()
                .gap_3()
                .text_color(rgb(palette.text_primary))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(header)
                .children(render_file_navigator_strip(
                    snap, ui, view_w, tr, palette, cache, window, cx,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_h(px(layout.min_body_height_px))
                        .max_h(px(layout.max_body_height_px))
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(body),
                )
                .child(footer),
        )
        .into_any_element()
}
