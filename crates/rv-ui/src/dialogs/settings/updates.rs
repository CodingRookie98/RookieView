// SPDX-License-Identifier: GPL-3.0-only
//! `Updates` Settings section: channel, auto-update mode, status, and manifest URL.

use fluent_bundle::FluentValue;
use gpui::{AnyElement, SharedString, div, prelude::*, rgb};
use rv_core::{Command, DEFAULT_UPDATE_MANIFEST_URL, UpdateChannel, UpdateState, ViewSnapshot};

use super::super::modal_controls::{
    ButtonLayout, ButtonVariant, DialogActionHost, DialogActions, checkbox_row, text_button,
};
use super::mode_after_toggle;
use crate::i18n::Translator;
use crate::theme::ThemePalette;
use crate::ui_actions::{UiAction, UiModalKind};
use crate::widgets::section::{button_row, heading};

fn update_status_text(snap: &ViewSnapshot<'_>, tr: &Translator) -> Option<String> {
    match snap.update.state {
        UpdateState::Idle => None,
        UpdateState::Checking => Some(tr.t("update-status-checking")),
        UpdateState::UpToDate => Some(tr.t("update-status-up-to-date-settings")),
        UpdateState::Unavailable(err) => Some(tr.t_args(
            "update-status-failed",
            &[("error", FluentValue::from(err.as_str()))],
        )),
        UpdateState::Available(info) => Some(tr.t_args(
            "update-available",
            &[("version", FluentValue::from(info.version.as_str()))],
        )),
        UpdateState::Downloading(progress) => Some(tr.t_args(
            "update-downloading-progress",
            &[
                ("version", FluentValue::from(progress.version.as_str())),
                (
                    "percent",
                    FluentValue::from(download_percent(
                        progress.downloaded_bytes,
                        progress.total_bytes,
                    )),
                ),
            ],
        )),
        UpdateState::ReadyToInstall(info) => Some(tr.t_args(
            "update-ready-to-install",
            &[("version", FluentValue::from(info.version.as_str()))],
        )),
        UpdateState::Failed(err) => Some(tr.t_args(
            "update-install-failed",
            &[("error", FluentValue::from(err.as_str()))],
        )),
    }
}

fn download_percent(downloaded: u64, total: u64) -> String {
    if total == 0 {
        return "0%".to_owned();
    }
    let pct = downloaded.min(total).saturating_mul(100) / total;
    format!("{pct}%")
}

pub(super) fn render_updates_section<C: DialogActionHost>(
    snap: &ViewSnapshot<'_>,
    show_update_advanced: bool,
    tr: &Translator,
    palette: &ThemePalette,
    actions: &DialogActions<C>,
) -> AnyElement {
    let channel_buttons = vec![
        text_button(
            "rv-settings-channel-stable",
            tr.t("settings-update-channel-stable"),
            ButtonVariant::from_active(snap.config.update_channel == UpdateChannel::Stable),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetUpdateChannel(UpdateChannel::Stable)),
            actions,
        ),
        text_button(
            "rv-settings-channel-preview",
            tr.t("settings-update-channel-preview"),
            ButtonVariant::from_active(snap.config.update_channel == UpdateChannel::Preview),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetUpdateChannel(UpdateChannel::Preview)),
            actions,
        ),
    ];
    let mode = snap.config.update_mode;
    let check_rows = vec![
        checkbox_row(
            "rv-settings-mode-check",
            tr.t("settings-update-mode-check"),
            mode.auto_check(),
            palette,
            UiAction::Dispatch(Command::SetUpdateMode(mode_after_toggle(
                mode,
                1,
                !mode.auto_check(),
            ))),
            actions,
        ),
        checkbox_row(
            "rv-settings-mode-download",
            tr.t("settings-update-mode-download"),
            mode.auto_download(),
            palette,
            UiAction::Dispatch(Command::SetUpdateMode(mode_after_toggle(
                mode,
                2,
                !mode.auto_download(),
            ))),
            actions,
        ),
        checkbox_row(
            "rv-settings-mode-apply",
            tr.t("settings-update-mode-apply"),
            mode.auto_apply_on_exit(),
            palette,
            UiAction::Dispatch(Command::SetUpdateMode(mode_after_toggle(
                mode,
                3,
                !mode.auto_apply_on_exit(),
            ))),
            actions,
        ),
    ];
    let mut check_col = div().flex().flex_col().gap_1();
    for row in check_rows {
        check_col = check_col.child(row);
    }

    let mut section = div()
        .flex()
        .flex_col()
        .gap_2()
        .child(heading(tr.t("settings-update-channel-label"), palette))
        .child(button_row(channel_buttons))
        .child(heading(tr.t("settings-update-mode-label"), palette))
        .child(check_col)
        .child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("settings-update-mode-note")),
        );
    if let Some(status) = update_status_text(snap, tr) {
        section = section.child(
            div()
                .text_xs()
                .text_color(rgb(palette.accent_text))
                .child(status),
        );
    }
    let mut action_buttons = Vec::new();
    if !matches!(
        snap.update.state,
        UpdateState::Downloading(_) | UpdateState::ReadyToInstall(_)
    ) {
        action_buttons.push(text_button(
            "rv-settings-check-now",
            tr.t("update-check-now"),
            ButtonVariant::from_active(matches!(snap.update.state, UpdateState::Checking)),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::CheckForUpdates { manual: true }),
            actions,
        ));
    }
    action_buttons.push(text_button(
        "rv-settings-open-update",
        tr.t("settings-open-update-dialog"),
        ButtonVariant::Active,
        ButtonLayout::Compact,
        palette,
        UiAction::OpenModal(UiModalKind::Update),
        actions,
    ));
    action_buttons.push(text_button(
        "rv-settings-update-advanced",
        if show_update_advanced {
            tr.t("settings-update-advanced-hide")
        } else {
            tr.t("settings-update-advanced-show")
        },
        ButtonVariant::from_active(show_update_advanced),
        ButtonLayout::Compact,
        palette,
        UiAction::ToggleUpdateAdvanced,
        actions,
    ));
    section = section.child(button_row(action_buttons));
    if show_update_advanced {
        section = section
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(tr.t("settings-update-manifest-url")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_secondary))
                    .child(SharedString::from(
                        snap.config.update_manifest_url.to_owned(),
                    )),
            )
            .child(button_row(vec![text_button(
                "rv-settings-update-url-reset",
                tr.t("settings-update-manifest-reset"),
                ButtonVariant::Default,
                ButtonLayout::Compact,
                palette,
                UiAction::Dispatch(Command::SetUpdateManifestUrl(
                    DEFAULT_UPDATE_MANIFEST_URL.to_owned(),
                )),
                actions,
            )]));
    }
    section.into_any_element()
}
