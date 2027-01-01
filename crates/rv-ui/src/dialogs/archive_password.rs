// SPDX-License-Identifier: GPL-3.0-only
//! Archive password modal: masked bullets, outer/inner layer labeling, header-only
//! explanation, error line, and RAR-only external CLI parameter notice.

use gpui::{AnyElement, Context, div, prelude::*, px, rgb};
use rv_core::{ArchiveErrorKind, PasswordScope, ViewSnapshot};

use crate::archive_flow::ArchivePasswordDialog;
use crate::i18n::Translator;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, UiAction};
use crate::widgets::button::{ButtonLayout, ButtonVariant, text_button};
use crate::widgets::modal_frame;

/// Modal title key: "Unlock Archive" when nested or encrypted-header, else "Enter Archive Password".
pub fn archive_password_title_key(scope: &PasswordScope) -> &'static str {
    if scope.layer_depth > 0 || scope.header_only {
        "archive-password-title-unlock"
    } else {
        "archive-password-title-input"
    }
}

/// Localized modal title for an archive password scope.
pub fn format_archive_password_title(
    archive_path: &std::path::Path,
    scope: &PasswordScope,
    tr: &Translator,
) -> String {
    let _ = archive_path;
    tr.t(archive_password_title_key(scope))
}

fn mask_segments(dialog: &ArchivePasswordDialog) -> (String, String, String, bool, bool) {
    let len = dialog.editor.chars().len();
    let (start, end) = dialog.editor.selection();
    let caret = dialog.editor.caret();
    let before = "•".repeat(start);
    let selected = "•".repeat(end.saturating_sub(start));
    let after = "•".repeat(len.saturating_sub(end));
    (before, selected, after, start < end, caret == len)
}

/// Build the masked bullet input row with selection highlight and caret.
fn input_row(dialog: &ArchivePasswordDialog, palette: &ThemePalette) -> AnyElement {
    let (before, selected, after, has_selection, _caret_at_end) = mask_segments(dialog);
    let mut row = div()
        .id("rv-archive-password-input")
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
        .flex_wrap()
        .overflow_hidden()
        .text_sm()
        .text_color(rgb(palette.text_primary));
    if !before.is_empty() {
        row = row.child(div().whitespace_nowrap().child(before));
    }
    if has_selection {
        row = row.child(
            div()
                .whitespace_nowrap()
                .px(px(1.0))
                .rounded_sm()
                .bg(rgb(palette.btn_active_bg))
                .text_color(rgb(palette.btn_active_text))
                .child(selected),
        );
    } else {
        row = row.child(
            div()
                .flex_none()
                .w(px(1.0))
                .h(px(16.0))
                .bg(rgb(palette.accent_text)),
        );
    }
    if !after.is_empty() {
        row = row.child(div().whitespace_nowrap().child(after));
    }
    row.into_any_element()
}

fn layer_label(dialog: &ArchivePasswordDialog, tr: &Translator) -> String {
    if dialog.scope.layer_depth > 0 {
        tr.t("archive-password-label-inner")
    } else {
        tr.t("archive-password-label-outer")
    }
}

fn error_text(dialog: &ArchivePasswordDialog, tr: &Translator) -> Option<String> {
    let kind = dialog.error_kind?;
    Some(match kind {
        ArchiveErrorKind::WrongPassword => tr.t("archive-password-wrong"),
        ArchiveErrorKind::EncryptedHeader => tr.t("archive-password-encrypted-header"),
        ArchiveErrorKind::PasswordRequired => tr.t("archive-password-required"),
        other => crate::error_format::format_archive_error_kind(other, tr),
    })
}

/// Render the active archive password modal.
pub fn render_archive_password_modal(
    _snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    view_w: f32,
    view_h: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> Option<AnyElement> {
    let dialog = ui.archive.password_modal.as_ref()?;
    let modal_w = (view_w - 24.0).clamp(300.0, 460.0);
    let max_h = (view_h - 24.0).max(180.0);
    let title = format_archive_password_title(&dialog.archive_path, &dialog.scope, tr);

    let mut card = modal_frame::card("rv-archive-password-modal", modal_w, palette, cx)
        .max_h(px(max_h))
        .overflow_hidden()
        .child(modal_frame::title_bar(title, None))
        .child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_secondary))
                .child(layer_label(dialog, tr)),
        )
        .child(
            div().text_xs().text_color(rgb(palette.text_primary)).child(
                dialog
                    .archive_path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            ),
        );
    if dialog.scope.header_only {
        card = card.child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_secondary))
                .child(tr.t("archive-password-encrypted-header")),
        );
    }
    card = card.child(input_row(dialog, palette)).child(
        div()
            .w_full()
            .min_w_0()
            .id("rv-archive-password-error")
            .text_xs()
            .text_color(rgb(palette.accent_text))
            .child(error_text(dialog, tr).unwrap_or_else(|| tr.t("archive-password-hint"))),
    );

    let now = std::time::Instant::now();
    let can_submit = dialog.can_submit(now);
    let submit = if can_submit {
        text_button(
            "rv-archive-password-submit",
            tr.t("archive-password-submit"),
            ButtonVariant::Active,
            ButtonLayout::Roomy,
            palette,
            UiAction::SubmitArchivePassword,
            cx,
        )
    } else {
        div()
            .id("rv-archive-password-submit")
            .px_3()
            .py_1()
            .rounded_sm()
            .border_1()
            .border_color(rgb(palette.btn_border))
            .bg(rgb(palette.btn_bg))
            .text_xs()
            .text_color(rgb(palette.text_muted))
            .child(tr.t("archive-password-submit"))
            .into_any_element()
    };
    let buttons = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap_2()
        .child(text_button(
            "rv-archive-password-cancel",
            tr.t("dialog-cancel"),
            ButtonVariant::Default,
            ButtonLayout::Roomy,
            palette,
            UiAction::CancelArchivePassword,
            cx,
        ))
        .child(submit);
    card = card.child(buttons);

    if dialog.is_external_rar {
        card = card.child(
            div()
                .id("rv-archive-rar-args-warning")
                .w_full()
                .min_w_0()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("archive-password-rar-args-warning")),
        );
    }
    Some(modal_frame::backdrop(
        "rv-archive-password-backdrop",
        palette,
        cx,
        card,
    ))
}
