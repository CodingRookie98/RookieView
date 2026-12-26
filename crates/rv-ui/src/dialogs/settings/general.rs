// SPDX-License-Identifier: GPL-3.0-only
//! `General` Settings section: theme and language preferences.

use gpui::{AnyElement, div, prelude::*, rgb};
use rv_core::{Command, LanguagePreference, ThemePreference, ViewSnapshot};

use super::super::modal_controls::{
    ButtonLayout, ButtonVariant, DialogActionHost, DialogActions, text_button,
};
use crate::i18n::Translator;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;
use crate::widgets::section::{button_row, heading};

pub(super) fn render_general_section<C: DialogActionHost>(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    actions: &DialogActions<C>,
) -> AnyElement {
    let theme_buttons = vec![
        text_button(
            "rv-settings-theme-system",
            tr.t("settings-theme-system"),
            ButtonVariant::from_active(snap.config.theme == ThemePreference::System),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetTheme(ThemePreference::System)),
            actions,
        ),
        text_button(
            "rv-settings-theme-dark",
            tr.t("settings-theme-dark"),
            ButtonVariant::from_active(snap.config.theme == ThemePreference::Dark),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetTheme(ThemePreference::Dark)),
            actions,
        ),
        text_button(
            "rv-settings-theme-light",
            tr.t("settings-theme-light"),
            ButtonVariant::from_active(snap.config.theme == ThemePreference::Light),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetTheme(ThemePreference::Light)),
            actions,
        ),
    ];
    let is_auto = matches!(snap.config.language, LanguagePreference::Auto);
    let is_en = matches!(
        &snap.config.language,
        LanguagePreference::Explicit(code) if code.eq_ignore_ascii_case("en")
    );
    let is_zh = matches!(
        &snap.config.language,
        LanguagePreference::Explicit(code) if code.eq_ignore_ascii_case("zh-cn")
    );
    let lang_buttons = vec![
        text_button(
            "rv-settings-lang-auto",
            tr.t("settings-language-auto"),
            ButtonVariant::from_active(is_auto),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetLanguage(LanguagePreference::Auto)),
            actions,
        ),
        text_button(
            "rv-settings-lang-en",
            tr.t("settings-language-en"),
            ButtonVariant::from_active(is_en),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetLanguage(LanguagePreference::Explicit(
                "en".to_owned(),
            ))),
            actions,
        ),
        text_button(
            "rv-settings-lang-zh",
            tr.t("settings-language-zh-cn"),
            ButtonVariant::from_active(is_zh),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetLanguage(LanguagePreference::Explicit(
                "zh-CN".to_owned(),
            ))),
            actions,
        ),
    ];
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(heading(tr.t("settings-theme-label"), palette))
        .child(button_row(theme_buttons))
        .child(heading(tr.t("settings-language-label"), palette))
        .child(button_row(lang_buttons))
        .child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("settings-instant-apply-hint")),
        )
        .into_any_element()
}
