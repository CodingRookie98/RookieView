// SPDX-License-Identifier: GPL-3.0-only
//! `F1` About RookieView informational modal dialog (v0.1.2 slim layout).

use fluent_bundle::FluentValue;
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, SharedString, div, prelude::*, px, rgb, rgba,
};
use rv_core::ViewSnapshot;

use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::shell::ViewerShell;
use crate::theme::{APP_AUTHOR, APP_REPO_URL, ThemePalette};
use crate::ui_actions::{UiAction, UiModalKind};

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

fn about_action_button(
    id: &'static str,
    label: impl Into<SharedString>,
    primary: bool,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let bg = if primary {
        palette.btn_active_bg
    } else {
        palette.btn_bg
    };
    let border = if primary {
        palette.btn_active_border
    } else {
        palette.btn_border
    };
    let text_color = if primary {
        palette.btn_active_text
    } else {
        palette.btn_text
    };
    let hover_bg = if primary {
        palette.btn_active_hover
    } else {
        palette.btn_hover
    };
    div()
        .id(id)
        .px_2()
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
    let close_hover = palette.btn_hover;
    div()
        .id("rv-about-backdrop")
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
                .id("rv-about-modal")
                .occlude()
                .w(px(modal_w))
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
                .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(tr.t("dialog-about-title")),
                        )
                        .child(
                            div()
                                .id("rv-about-close-x")
                                .flex()
                                .items_center()
                                .justify_center()
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .bg(rgb(palette.btn_bg))
                                .text_color(rgb(palette.btn_text))
                                .cursor_pointer()
                                .hover(move |style| style.bg(rgb(close_hover)))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.handle_ui_action(UiAction::CloseModal, window, cx);
                                }))
                                .child(icon(UiIcon::X, 12.0, palette.btn_text)),
                        ),
                )
                .child(
                    div()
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
                        .child(tr.t("dialog-about-tagline")),
                )
                .child(
                    div()
                        .pt_2()
                        .border_t_1()
                        .border_color(rgb(palette.surface_divider))
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(about_action_button(
                            "rv-about-open-settings",
                            tr.t("dialog-about-open-settings"),
                            true,
                            palette,
                            UiAction::OpenModal(UiModalKind::Settings),
                            cx,
                        ))
                        .child(about_action_button(
                            "rv-about-whats-new",
                            tr.t("dialog-about-whats-new"),
                            false,
                            palette,
                            UiAction::OpenModal(UiModalKind::WhatsNew),
                            cx,
                        ))
                        .child(about_action_button(
                            "rv-about-close-btn",
                            tr.t("dialog-close"),
                            false,
                            palette,
                            UiAction::CloseModal,
                            cx,
                        )),
                ),
        )
        .into_any_element()
}
