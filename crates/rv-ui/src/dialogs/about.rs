// SPDX-License-Identifier: GPL-3.0-only
//! `F1` About RookieView informational modal dialog.

use fluent_bundle::FluentValue;
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, SharedString, div, prelude::*, px, rgb, rgba,
};
use rv_core::{
    Command, LanguagePreference, ThemePreference, UpdateChannel, UpdateState, ViewSnapshot,
};

use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::shell::ViewerShell;
use crate::theme::{APP_AUTHOR, APP_REPO_URL, ThemePalette};
use crate::ui_actions::UiAction;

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

fn about_option_button(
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
    let hover_bg = if active {
        palette.btn_active_hover
    } else {
        palette.btn_hover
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
        .hover(move |s| s.bg(rgb(hover_bg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(label.into())
        .into_any_element()
}

fn format_update_feedback(
    snap: &ViewSnapshot<'_>,
    version: &str,
    tr: &Translator,
) -> Option<String> {
    match snap.update_state {
        UpdateState::Idle => None,
        UpdateState::Checking => Some(tr.t("update-status-checking")),
        UpdateState::UpToDate => Some(tr.t_args(
            "update-status-up-to-date",
            &[("version", FluentValue::from(version))],
        )),
        UpdateState::Unavailable(err) => Some(tr.t_args(
            "update-status-failed",
            &[("error", FluentValue::from(err.as_str()))],
        )),
        UpdateState::Available(info) => {
            let badge = match info.channel {
                UpdateChannel::Stable => tr.t("update-channel-stable"),
                UpdateChannel::Preview => tr.t("update-channel-preview"),
            };
            Some(format!(
                "{badge} {}",
                tr.t_args(
                    "update-available",
                    &[("version", FluentValue::from(info.version.as_str()))]
                )
            ))
        }
    }
}

/// Render the `About` RookieView modal dialog with author, repository, theme, language,
/// update channel, and logs actions.
pub fn render_about_modal(
    snap: &ViewSnapshot<'_>,
    version: &str,
    view_w: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let modal_w = (view_w - 24.0).clamp(280.0, 420.0);
    let is_auto = matches!(snap.language, LanguagePreference::Auto);
    let is_en = matches!(
        snap.language,
        LanguagePreference::Explicit(code) if code.eq_ignore_ascii_case("en")
    );
    let is_zh = matches!(
        snap.language,
        LanguagePreference::Explicit(code) if code.eq_ignore_ascii_case("zh-cn")
    );
    let is_preview = snap.update_channel == UpdateChannel::Preview;
    let next_channel = if is_preview {
        UpdateChannel::Stable
    } else {
        UpdateChannel::Preview
    };

    let mut update_section = div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("settings-update-channel-label")),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap_1()
                .child(about_option_button(
                    "rv-about-preview-toggle",
                    tr.t("update-include-preview"),
                    is_preview,
                    palette,
                    UiAction::Dispatch(Command::SetUpdateChannel(next_channel)),
                    cx,
                ))
                .child(about_option_button(
                    "rv-about-check-updates",
                    tr.t("update-check-now"),
                    matches!(snap.update_state, UpdateState::Checking),
                    palette,
                    UiAction::Dispatch(Command::CheckForUpdates { manual: true }),
                    cx,
                )),
        );

    if let Some(status) = format_update_feedback(snap, version, tr) {
        update_section = update_section.child(
            div()
                .text_xs()
                .text_color(rgb(palette.accent_text))
                .child(status),
        );
    }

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
                                .hover(move |s| s.bg(rgb(close_hover)))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(palette.text_muted))
                                .child(tr.t("settings-theme-label")),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap_1()
                                .child(about_option_button(
                                    "rv-about-theme-system",
                                    tr.t("settings-theme-system"),
                                    snap.theme == ThemePreference::System,
                                    palette,
                                    UiAction::Dispatch(Command::SetTheme(ThemePreference::System)),
                                    cx,
                                ))
                                .child(about_option_button(
                                    "rv-about-theme-dark",
                                    tr.t("settings-theme-dark"),
                                    snap.theme == ThemePreference::Dark,
                                    palette,
                                    UiAction::Dispatch(Command::SetTheme(ThemePreference::Dark)),
                                    cx,
                                ))
                                .child(about_option_button(
                                    "rv-about-theme-light",
                                    tr.t("settings-theme-light"),
                                    snap.theme == ThemePreference::Light,
                                    palette,
                                    UiAction::Dispatch(Command::SetTheme(ThemePreference::Light)),
                                    cx,
                                )),
                        ),
                )
                .child(
                    div()
                        .pt_2()
                        .border_t_1()
                        .border_color(rgb(palette.surface_divider))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(palette.text_muted))
                                .child(tr.t("settings-language-label")),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap_1()
                                .child(about_option_button(
                                    "rv-about-lang-auto",
                                    tr.t("settings-language-auto"),
                                    is_auto,
                                    palette,
                                    UiAction::Dispatch(Command::SetLanguage(
                                        LanguagePreference::Auto,
                                    )),
                                    cx,
                                ))
                                .child(about_option_button(
                                    "rv-about-lang-en",
                                    tr.t("settings-language-en"),
                                    is_en,
                                    palette,
                                    UiAction::Dispatch(Command::SetLanguage(
                                        LanguagePreference::Explicit("en".to_owned()),
                                    )),
                                    cx,
                                ))
                                .child(about_option_button(
                                    "rv-about-lang-zh",
                                    tr.t("settings-language-zh-cn"),
                                    is_zh,
                                    palette,
                                    UiAction::Dispatch(Command::SetLanguage(
                                        LanguagePreference::Explicit("zh-CN".to_owned()),
                                    )),
                                    cx,
                                )),
                        ),
                )
                .child(update_section)
                .child(
                    div()
                        .pt_2()
                        .border_t_1()
                        .border_color(rgb(palette.surface_divider))
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(about_option_button(
                            "rv-about-open-logs",
                            tr.t("dialog-about-open-logs"),
                            false,
                            palette,
                            UiAction::Dispatch(Command::OpenLogsDir),
                            cx,
                        ))
                        .child(
                            div()
                                .id("rv-about-close-btn")
                                .px_3()
                                .py_1()
                                .rounded_sm()
                                .bg(rgb(palette.btn_active_bg))
                                .text_color(rgb(palette.btn_active_text))
                                .text_xs()
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.handle_ui_action(UiAction::CloseModal, window, cx);
                                }))
                                .child(tr.t("dialog-close")),
                        ),
                ),
        )
        .into_any_element()
}
