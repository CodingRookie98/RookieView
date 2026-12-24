// SPDX-License-Identifier: GPL-3.0-only
//! Delete confirmation modal and D-05 `TrashUnsupported` choice dialog.

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, SharedString, div, prelude::*, px, rgb};
use rv_core::{DeleteMode, ViewSnapshot};

use crate::delete_flow::{DeleteDialog, grouped_delete_file_names};
use crate::i18n::Translator;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, UiAction};
use crate::widgets::button::{ButtonLayout, ButtonVariant, text_button};
use crate::widgets::checkbox::checkbox_row;
use crate::widgets::modal_frame;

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
                        .font_weight(gpui::FontWeight::SEMIBOLD)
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
        .child(text_button(
            "rv-delete-cancel",
            tr.t("dialog-cancel"),
            ButtonVariant::Active,
            ButtonLayout::Roomy,
            palette,
            UiAction::CloseModal,
            cx,
        ))
        .child(text_button(
            "rv-delete-confirm",
            confirm_label,
            if danger {
                ButtonVariant::Danger
            } else {
                ButtonVariant::Default
            },
            ButtonLayout::Roomy,
            palette,
            UiAction::ConfirmDelete,
            cx,
        ));

    let file_line = tr.t_args(
        "delete-dialog-file-line",
        &[("name", FluentValue::from(file_name))],
    );
    let dont_ask_row = checkbox_label.map(|label| {
        div()
            .w_full()
            .flex()
            .flex_row()
            .justify_start()
            .child(checkbox_row(
                "rv-delete-dont-ask",
                label,
                checkbox_checked,
                palette,
                UiAction::ToggleDeleteDontAskAgain,
                cx,
            ))
            .into_any_element()
    });

    let card = modal_frame::card("rv-delete-modal", modal_w, palette, cx)
        .max_h(px(max_h))
        .overflow_hidden()
        .child(modal_frame::title_bar(grouped_title, None))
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
        .children(dont_ask_row)
        .child(buttons);
    Some(modal_frame::backdrop(
        "rv-delete-backdrop",
        palette,
        cx,
        card,
    ))
}
