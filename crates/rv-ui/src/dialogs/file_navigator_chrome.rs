// SPDX-License-Identifier: GPL-3.0-only
//! Header, sort controls, and footer builders for the lazy [`FileNavigatorView`] modal.

use fluent_bundle::FluentValue;
use gpui::{AnyElement, FontWeight, SharedString, div, prelude::*, rgb};
use rv_core::ViewSnapshot;

use super::file_navigator::{SortColumn, render_nav_sort_button};
use super::file_navigator_view::FileNavigatorView;
use super::modal_controls::{DialogActions, close_button};
use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::theme::ThemePalette;
use crate::ui_actions::{FileNavViewMode, UiAction};

pub(crate) fn build_header_footer(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    view_mode: FileNavViewMode,
    selected_raw: usize,
    actions: &DialogActions<FileNavigatorView>,
) -> (AnyElement, AnyElement) {
    let total = snap.document.files.len();
    let selected = if total == 0 {
        0
    } else {
        selected_raw.min(total - 1)
    };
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
                .child(super::modal_controls::text_button(
                    "rv-nav-view-list",
                    tr.t("dialog-filenav-list"),
                    super::modal_controls::ButtonVariant::from_active(
                        view_mode == FileNavViewMode::List,
                    ),
                    super::modal_controls::ButtonLayout::Compact,
                    palette,
                    UiAction::SetFileNavView(FileNavViewMode::List),
                    actions,
                ))
                .child(super::modal_controls::text_button(
                    "rv-nav-view-grid",
                    tr.t("dialog-filenav-grid"),
                    super::modal_controls::ButtonVariant::from_active(
                        view_mode == FileNavViewMode::Grid,
                    ),
                    super::modal_controls::ButtonLayout::Compact,
                    palette,
                    UiAction::SetFileNavView(FileNavViewMode::Grid),
                    actions,
                ))
                .child(render_nav_sort_button(
                    "rv-nav-sort-name",
                    tr.t("dialog-filenav-sort-name"),
                    SortColumn::Name,
                    snap.document.sort_order,
                    palette,
                    actions,
                ))
                .child(render_nav_sort_button(
                    "rv-nav-sort-date",
                    tr.t("dialog-filenav-sort-date"),
                    SortColumn::Date,
                    snap.document.sort_order,
                    palette,
                    actions,
                ))
                .child(render_nav_sort_button(
                    "rv-nav-sort-size",
                    tr.t("dialog-filenav-sort-size"),
                    SortColumn::Size,
                    snap.document.sort_order,
                    palette,
                    actions,
                ))
                .child(render_nav_sort_button(
                    "rv-nav-sort-type",
                    tr.t("dialog-filenav-sort-type"),
                    SortColumn::Type,
                    snap.document.sort_order,
                    palette,
                    actions,
                ))
                .child(close_button(
                    "rv-nav-close",
                    icon(UiIcon::X, 12.0, palette.btn_text),
                    palette,
                    UiAction::CloseModal,
                    actions,
                )),
        );
    let selected_path_text: SharedString = snap
        .document
        .files
        .get(selected)
        .map(|path| path.display().to_string())
        .unwrap_or_default()
        .into();
    let footer = div()
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .gap_2()
        .child(
            div().flex().flex_col().overflow_hidden().child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(selected_path_text),
            ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap_2()
                .child(super::modal_controls::text_button(
                    "rv-nav-cancel",
                    tr.t("dialog-cancel"),
                    super::modal_controls::ButtonVariant::Default,
                    super::modal_controls::ButtonLayout::Compact,
                    palette,
                    UiAction::CloseModal,
                    actions,
                ))
                .child(super::modal_controls::text_button(
                    "rv-nav-open",
                    tr.t("dialog-open"),
                    super::modal_controls::ButtonVariant::Active,
                    super::modal_controls::ButtonLayout::Compact,
                    palette,
                    UiAction::ConfirmFileNavJump,
                    actions,
                )),
        );
    (header.into_any_element(), footer.into_any_element())
}
