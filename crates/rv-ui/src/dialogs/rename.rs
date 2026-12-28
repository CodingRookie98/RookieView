// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.0 F2 rename dialog: live-validated filename input rendered over the viewer.

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, div, prelude::*, px, rgb};
use rv_core::{RenameFilenameError, ViewSnapshot};

use crate::i18n::Translator;
use crate::rename_flow::rename_extension_changed;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, UiAction};
use crate::widgets::button::{ButtonLayout, ButtonVariant, text_button};
use crate::widgets::modal_frame;

/// Localize a filename validation error from `rv_core::validate_rename_filename`.
pub fn format_rename_validation_error(error: RenameFilenameError, tr: &Translator) -> String {
    match error {
        RenameFilenameError::Empty => tr.t("rename-error-empty"),
        RenameFilenameError::DotEntry => tr.t("rename-error-dot-entry"),
        RenameFilenameError::PathSeparator => tr.t("rename-error-separator"),
        RenameFilenameError::InvalidCharacter(ch) => tr.t_args(
            "rename-error-invalid-char",
            &[("char", FluentValue::from(ch.to_string()))],
        ),
        RenameFilenameError::TrailingDotOrSpace => tr.t("rename-error-trailing"),
        RenameFilenameError::ReservedDeviceName => tr.t("rename-error-reserved"),
    }
}

/// Render the active F2 rename modal with selected text or caret and live validation.
pub fn render_rename_modal(
    _snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    view_w: f32,
    view_h: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> Option<AnyElement> {
    let dialog = ui.rename_dialog.as_ref()?;
    let _ = view_h;
    let modal_w = (view_w - 24.0).clamp(320.0, 540.0);
    let text = dialog.new_name();
    let chars: Vec<char> = text.chars().collect();
    let (selection_start, selection_end) = dialog.editor.selection();
    let selected: String = chars[selection_start..selection_end].iter().collect();
    let before: String = chars[..selection_start].iter().collect();
    let after: String = chars[selection_end..].iter().collect();

    let mut input_row = div()
        .id("rv-rename-input")
        .w_full()
        .min_h(px(30.0))
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(rgb(palette.row_alt_bg))
        .border_1()
        .border_color(rgb(palette.btn_active_border))
        .flex()
        .items_center()
        .overflow_hidden()
        .text_sm()
        .text_color(rgb(palette.text_primary));
    if !before.is_empty() {
        input_row = input_row.child(div().whitespace_nowrap().child(before));
    }
    if selection_start < selection_end {
        input_row = input_row.child(
            div()
                .whitespace_nowrap()
                .px(px(1.0))
                .rounded_sm()
                .bg(rgb(palette.btn_active_bg))
                .text_color(rgb(palette.btn_active_text))
                .child(selected),
        );
    } else {
        input_row = input_row.child(
            div()
                .flex_none()
                .w(px(1.0))
                .h(px(16.0))
                .bg(rgb(palette.accent_text)),
        );
    }
    if !after.is_empty() {
        input_row = input_row.child(div().whitespace_nowrap().child(after));
    }
    if text.is_empty() && selection_start == selection_end {
        input_row = input_row.child(div().text_color(rgb(palette.text_muted)).child(" "));
    }

    let validation_line = match dialog.validation() {
        Ok(()) => div()
            .text_xs()
            .text_color(rgb(palette.text_muted))
            .child(tr.t("rename-dialog-hint")),
        Err(error) => div()
            .text_xs()
            .text_color(rgb(palette.text_primary))
            .child(format_rename_validation_error(error, tr)),
    };
    let extension_warning =
        if dialog.validation().is_ok() && rename_extension_changed(&dialog.original_name, &text) {
            Some(
                div()
                    .id("rv-rename-ext-warning")
                    .text_xs()
                    .text_color(rgb(palette.accent_text))
                    .child(tr.t("rename-dialog-extension-warning")),
            )
        } else {
            None
        };

    let confirm_button = if dialog.can_confirm() {
        text_button(
            "rv-rename-confirm",
            tr.t("rename-dialog-confirm"),
            ButtonVariant::Active,
            ButtonLayout::Roomy,
            palette,
            UiAction::ConfirmRename,
            cx,
        )
    } else {
        div()
            .id("rv-rename-confirm")
            .px_3()
            .py_1()
            .rounded_sm()
            .border_1()
            .border_color(rgb(palette.btn_border))
            .bg(rgb(palette.btn_bg))
            .text_xs()
            .text_color(rgb(palette.text_muted))
            .child(tr.t("rename-dialog-confirm"))
            .into_any_element()
    };

    let buttons = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_end()
        .gap_2()
        .child(text_button(
            "rv-rename-cancel",
            tr.t("dialog-cancel"),
            ButtonVariant::Default,
            ButtonLayout::Roomy,
            palette,
            UiAction::CloseModal,
            cx,
        ))
        .child(confirm_button);

    let mut card = modal_frame::card("rv-rename-modal", modal_w, palette, cx)
        .child(modal_frame::title_bar(tr.t("rename-dialog-title"), None))
        .child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_secondary))
                .child(tr.t("rename-dialog-label")),
        )
        .child(input_row)
        .child(validation_line);
    if let Some(warning) = extension_warning {
        card = card.child(warning);
    }
    let card = card.child(buttons);
    Some(modal_frame::backdrop(
        "rv-rename-backdrop",
        palette,
        cx,
        card,
    ))
}
