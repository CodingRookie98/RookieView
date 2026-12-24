// SPDX-License-Identifier: GPL-3.0-only
//! `F1` About RookieView informational modal dialog (v0.1.2 slim layout).

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, MouseButton, div, prelude::*, rgb};
use rv_core::ViewSnapshot;

use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::shell::ViewerShell;
use crate::theme::{APP_AUTHOR, APP_REPO_URL, ThemePalette};
use crate::ui_actions::{UiAction, UiModalKind};
use crate::widgets::button::{ButtonLayout, ButtonVariant, text_button};
use crate::widgets::modal_frame;

/// Format the product version line displayed inside the `About` modal (English default).
pub fn format_about_version(version: &str) -> String {
    format_about_version_localized(version, &Translator::default())
}

/// Format the product version line displayed inside the `About` modal using `tr`.
pub fn format_about_version_localized(version: &str, tr: &Translator) -> String {
    tr.t_args(
        "dialog-about-version",
        &[("version", FluentValue::from(version))],
    )
}

/// Format the product author line displayed inside the `About` modal using `tr`.
pub fn format_about_author_localized(tr: &Translator) -> String {
    tr.t_args(
        "dialog-about-author",
        &[("author", FluentValue::from(APP_AUTHOR))],
    )
}

/// Render the slimmed `About` modal: product metadata plus Settings and What's New entries.
pub fn render_about_modal(
    _snap: &ViewSnapshot<'_>,
    version: &str,
    view_w: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let modal_w = (view_w - 24.0).clamp(280.0, 420.0);
    let body = div()
        .flex()
        .flex_col()
        .gap_1()
        .text_xs()
        .text_color(rgb(palette.text_secondary))
        .child(format_about_version_localized(version, tr))
        .child(format_about_author_localized(tr))
        .child(
            div()
                .id("rv-about-repo-link")
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_click(cx.listener(|this, _, window, cx| {
                    this.handle_ui_action(
                        UiAction::OpenReleaseUrl(APP_REPO_URL.to_owned()),
                        window,
                        cx,
                    );
                }))
                .child(format!("{}:", tr.t("dialog-about-repo")))
                .child(
                    div()
                        .text_color(rgb(palette.accent_text))
                        .child(APP_REPO_URL),
                ),
        )
        .child(tr.t("dialog-about-license"))
        .child(tr.t("dialog-about-stack"))
        .child(tr.t("dialog-about-tagline"));
    let actions = div()
        .pt_2()
        .border_t_1()
        .border_color(rgb(palette.surface_divider))
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(text_button(
            "rv-about-open-settings",
            tr.t("dialog-about-open-settings"),
            ButtonVariant::Active,
            ButtonLayout::Compact,
            palette,
            UiAction::OpenModal(UiModalKind::Settings),
            cx,
        ))
        .child(text_button(
            "rv-about-whats-new",
            tr.t("dialog-about-whats-new"),
            ButtonVariant::Default,
            ButtonLayout::Compact,
            palette,
            UiAction::OpenModal(UiModalKind::WhatsNew),
            cx,
        ))
        .child(text_button(
            "rv-about-close-btn",
            tr.t("dialog-close"),
            ButtonVariant::Default,
            ButtonLayout::Compact,
            palette,
            UiAction::CloseModal,
            cx,
        ));
    let card = modal_frame::card("rv-about-modal", modal_w, palette, cx)
        .child(modal_frame::title_bar(
            tr.t("dialog-about-title"),
            Some(modal_frame::close_button(
                "rv-about-close-x",
                icon(UiIcon::X, 12.0, palette.btn_text),
                palette,
                UiAction::CloseModal,
                cx,
            )),
        ))
        .child(body)
        .child(actions);
    modal_frame::backdrop("rv-about-backdrop", palette, cx, card)
}
