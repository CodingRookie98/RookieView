// SPDX-License-Identifier: GPL-3.0-only
//! Delete confirmation modal and D-05 `TrashUnsupported` choice dialog.

use fluent_bundle::FluentValue;
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, SharedString, div, prelude::*, px, rgb, rgba,
};
use rv_core::{DeleteMode, ViewSnapshot};

use crate::delete_flow::{DeleteDialog, grouped_delete_file_names};
use crate::i18n::Translator;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, UiAction};

fn delete_dialog_button(
    id: &'static str,
    label: impl Into<SharedString>,
    danger: bool,
    default_focus: bool,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let (bg, border, text_color, hover_bg) = if danger {
        (
            palette.danger_btn_bg,
            palette.danger_btn_bg,
            palette.btn_active_text,
            palette.btn_active_hover,
        )
    } else if default_focus {
        (
            palette.btn_active_bg,
            palette.btn_active_border,
            palette.btn_active_text,
            palette.btn_active_hover,
        )
    } else {
        (
            palette.btn_bg,
            palette.btn_border,
            palette.btn_text,
            palette.btn_hover,
        )
    };
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_sm()
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(border))
        .text_xs()
        .text_color(rgb(text_color))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover_bg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(label.into())
        .into_any_element()
}

fn dont_ask_checkbox(
    label: String,
    checked: bool,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let box_border = if checked {
        palette.btn_active_border
    } else {
        palette.btn_border
    };
    let hover_bg = palette.row_alt_bg;
    let mut indicator = div()
        .w(px(14.0))
        .h(px(14.0))
        .flex_shrink_0()
        .rounded_sm()
        .border_1()
        .border_color(rgb(box_border))
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(palette.surface_bg));
    if checked {
        indicator = indicator.child(
            div()
                .w(px(8.0))
                .h(px(8.0))
                .rounded_sm()
                .bg(rgb(palette.accent_text)),
        );
    }
    div()
        .id("rv-delete-dont-ask")
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_1()
        .py_1()
        .rounded_sm()
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover_bg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|this, _, window, cx| {
            this.handle_ui_action(UiAction::ToggleDeleteDontAskAgain, window, cx);
        }))
        .child(indicator)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .text_color(rgb(palette.text_primary))
                .child(label),
        )
        .into_any_element()
}

/// Render the active delete confirmation or `TrashUnsupported` dialog.
pub fn render_delete_confirm_modal(
    _snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    view_w: f32,
    view_h: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> Option<AnyElement> {
    let dialog = ui.delete_dialog.as_ref()?;
    let modal_w = (view_w - 24.0).clamp(280.0, 440.0);
    let max_h = (view_h - 24.0).max(140.0);
    let file_name = dialog
        .path()
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| dialog.path().display().to_string());

    let (title, message, confirm_label, danger, checkbox_label, checkbox_checked) = match dialog {
        DeleteDialog::Confirm { .. } => match dialog.mode() {
            DeleteMode::RecycleBin => (
                tr.t("delete-dialog-title-trash"),
                tr.t("delete-dialog-message-trash"),
                tr.t("delete-dialog-confirm-trash"),
                false,
                Some(tr.t("delete-dialog-dont-ask")),
                dialog.dont_ask_again(),
            ),
            DeleteMode::Permanent => (
                tr.t("delete-dialog-title-permanent"),
                tr.t("delete-dialog-message-permanent"),
                tr.t("delete-dialog-confirm-permanent"),
                true,
                None,
                false,
            ),
        },
        DeleteDialog::TrashUnsupported { .. } => (
            tr.t("delete-dialog-trash-unsupported-title"),
            tr.t("delete-dialog-trash-unsupported-message"),
            tr.t("delete-dialog-confirm-permanent"),
            true,
            None,
            false,
        ),
    };
    let grouped_files = if dialog.target().linked_companions.is_empty() {
        Vec::new()
    } else {
        grouped_delete_file_names(dialog.target())
    };
    let checkbox_label = if dialog.allows_dont_ask() {
        checkbox_label
    } else {
        None
    };
    let grouped_title =
        if grouped_files.is_empty() || matches!(dialog, DeleteDialog::TrashUnsupported { .. }) {
            title
        } else {
            tr.t("delete-dialog-grouped-title")
        };
    let grouped_block = if grouped_files.is_empty() {
        None
    } else {
        let mut names_col = div().flex().flex_col().gap(px(2.0));
        for name in &grouped_files {
            names_col = names_col.child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_primary))
                    .child(SharedString::from(name.clone())),
            );
        }
        Some(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap_1()
                .px_2()
                .py_2()
                .rounded_sm()
                .bg(rgb(palette.row_alt_bg))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(palette.accent_text))
                        .child(tr.t("delete-dialog-grouped-files-label")),
                )
                .child(names_col),
        )
    };
    let grouped_note = if grouped_files.is_empty() {
        None
    } else {
        Some(
            div()
                .text_xs()
                .text_color(rgb(palette.text_secondary))
                .child(tr.t("delete-dialog-grouped-preserve-note")),
        )
    };

    let buttons = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap_2()
        .child(delete_dialog_button(
            "rv-delete-cancel",
            tr.t("dialog-cancel"),
            false,
            true,
            palette,
            UiAction::CloseModal,
            cx,
        ))
        .child(delete_dialog_button(
            "rv-delete-confirm",
            confirm_label,
            danger,
            false,
            palette,
            UiAction::ConfirmDelete,
            cx,
        ));

    let file_line = tr.t_args(
        "delete-dialog-file-line",
        &[("name", FluentValue::from(file_name))],
    );
    let checkbox_row = checkbox_label.map(|label| {
        div()
            .w_full()
            .flex()
            .flex_row()
            .justify_start()
            .child(dont_ask_checkbox(label, checkbox_checked, palette, cx))
            .into_any_element()
    });

    Some(
        div()
            .id("rv-delete-backdrop")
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
                    .id("rv-delete-modal")
                    .occlude()
                    .w(px(modal_w))
                    .max_h(px(max_h))
                    .bg(rgb(palette.surface_elevated_bg))
                    .border_1()
                    .border_color(rgb(palette.surface_border))
                    .rounded_lg()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .overflow_hidden()
                    .text_color(rgb(palette.text_primary))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(grouped_title),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .px_2()
                            .py_2()
                            .rounded_sm()
                            .bg(rgb(palette.row_alt_bg))
                            .text_xs()
                            .text_color(rgb(palette.text_primary))
                            .child(file_line),
                    )
                    .children(grouped_block)
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(palette.text_secondary))
                            .child(message),
                    )
                    .children(grouped_note)
                    .children(checkbox_row)
                    .child(buttons),
            )
            .into_any_element(),
    )
}
