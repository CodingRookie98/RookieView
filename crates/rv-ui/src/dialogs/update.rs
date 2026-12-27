// SPDX-License-Identifier: GPL-3.0-only
//! Unified update dialog, post-upgrade What's New dialog, and embedded bilingual notes.

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px, rgb};
use rv_core::{
    Command, LocalizedReleaseNotes, UpdateAsset, UpdateInfo, UpdateNotes, UpdateState, ViewSnapshot,
};

use super::modal_controls::{
    ButtonLayout, ButtonVariant, DialogActionHost, DialogActions, backdrop, card, close_button,
    text_button,
};
use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::theme::{APP_REPO_URL, ThemePalette};
use crate::ui_actions::{ShellUiState, UiAction};
use crate::widgets::modal_frame;
use crate::widgets::section::action_row;

/// Returns translated `(category label, entries)` groups for `localized`, skipping empty categories.
pub fn localized_note_groups<'a>(
    localized: &'a LocalizedReleaseNotes,
    tr: &Translator,
) -> Vec<(String, &'a [String])> {
    let mut groups = Vec::new();
    if !localized.added.is_empty() {
        groups.push((tr.t("release-notes-added"), localized.added.as_slice()));
    }
    if !localized.changed.is_empty() {
        groups.push((tr.t("release-notes-changed"), localized.changed.as_slice()));
    }
    if !localized.fixed.is_empty() {
        groups.push((tr.t("release-notes-fixed"), localized.fixed.as_slice()));
    }
    groups
}

/// Formats a byte count into a compact human-readable size string.
pub fn format_bytes_human(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = 1024 * 1024;
    const GIB: u64 = 1024 * 1024 * 1024;
    if bytes >= GIB {
        format!("{:.1} GB", bytes as f64 / GIB as f64)
    } else if bytes >= MIB {
        format!("{:.1} MB", bytes as f64 / MIB as f64)
    } else if bytes >= KIB {
        format!("{:.1} KB", bytes as f64 / KIB as f64)
    } else {
        format!("{bytes} B")
    }
}

/// Picks the asset shown in the update dialog for size/progress display.
pub fn preferred_update_asset(info: &UpdateInfo) -> Option<&UpdateAsset> {
    [
        "windows-x64-installer",
        "windows-x64-portable",
        "linux-x64-tarball",
    ]
    .iter()
    .find_map(|key| info.assets.get(*key))
    .or_else(|| info.assets.values().next())
}

pub fn download_percent_label(downloaded: u64, total: u64) -> String {
    if total == 0 {
        return "0%".to_owned();
    }
    let percent = downloaded.min(total).saturating_mul(100) / total;
    format!("{percent}%")
}

/// Gap kept between the What's New card and the viewport edges.
pub const WHATS_NEW_VIEWPORT_MARGIN: f32 = 24.0;
/// Vertical space reserved for the pinned card chrome: padding, border, title bar, subtitle,
/// footer buttons, and the flex gaps between them. Only the notes body may yield height.
pub const WHATS_NEW_CHROME_RESERVED: f32 = 168.0;
/// Preferred ceiling for the scrolling notes body on tall viewports.
pub const WHATS_NEW_BODY_MAX_HEIGHT: f32 = 420.0;

/// Viewport-derived geometry for the What's New card.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WhatsNewModalMetrics {
    /// Card width.
    pub width: f32,
    /// Maximum card height, always inside the viewport minus the outer margin.
    pub max_card_height: f32,
    /// Maximum height of the scrolling notes body; the title bar and footer never scroll.
    pub max_body_height: f32,
}

/// Size the What's New card and its scrolling notes body from the logical viewport.
///
/// Only the notes body yields height, so long release-note lists stay reachable at 150% DPI or
/// in short windows while the title bar and footer buttons remain inside the viewport.
pub fn whats_new_modal_metrics(view_w: f32, view_h: f32) -> WhatsNewModalMetrics {
    let width = if view_w.is_finite() {
        (view_w - 32.0).clamp(360.0, 520.0)
    } else {
        520.0
    };
    let max_card_height = if view_h.is_finite() {
        (view_h - WHATS_NEW_VIEWPORT_MARGIN).max(0.0)
    } else {
        WHATS_NEW_CHROME_RESERVED + WHATS_NEW_BODY_MAX_HEIGHT
    };
    let max_body_height =
        (max_card_height - WHATS_NEW_CHROME_RESERVED).clamp(0.0, WHATS_NEW_BODY_MAX_HEIGHT);
    WhatsNewModalMetrics {
        width,
        max_card_height,
        max_body_height,
    }
}

fn render_notes_block(notes: &UpdateNotes, tr: &Translator, palette: &ThemePalette) -> AnyElement {
    let localized = notes.localized(tr.locale());
    let mut block = div().flex().flex_col().gap_1();
    for (category, entries) in localized_note_groups(localized, tr) {
        block = block.child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(palette.text_secondary))
                .child(category),
        );
        for entry in entries {
            block = block.child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_primary))
                    .child(SharedString::from(format!("- {entry}"))),
            );
        }
    }
    block.into_any_element()
}

/// Render the What's New notes list as the only vertically scrolling part of the modal.
fn render_whats_new_notes_body(
    notes: &UpdateNotes,
    max_body_height: f32,
    tr: &Translator,
    palette: &ThemePalette,
) -> AnyElement {
    div()
        .id("rv-whats-new-notes")
        .flex()
        .flex_col()
        .min_h_0()
        .max_h(px(max_body_height))
        .overflow_y_scroll()
        .pr_1()
        .child(render_notes_block(notes, tr, palette))
        .into_any_element()
}

fn progress_bar(downloaded: u64, total: u64, palette: &ThemePalette) -> AnyElement {
    let fraction = if total == 0 {
        0.0_f32
    } else {
        (downloaded as f64 / total as f64).clamp(0.0, 1.0) as f32
    };
    let track_width = 360.0 * fraction;
    div()
        .w_full()
        .h(px(8.0))
        .rounded_full()
        .bg(rgb(palette.progress_track_bg))
        .child(
            div()
                .w(px(track_width))
                .h_full()
                .rounded_full()
                .bg(rgb(palette.progress_fill_bg)),
        )
        .into_any_element()
}

/// Render the unified Update dialog (bilingual notes, size, progress, cancel, apply, fallbacks).
pub fn render_update_dialog<C: DialogActionHost>(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    view_w: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<C>,
) -> AnyElement {
    let actions = DialogActions::from_context(cx);
    render_update_view(snap, ui, view_w, tr, palette, &actions)
}

/// Render the unified Update dialog from a child view with explicit action routing.
pub(crate) fn render_update_view<C: DialogActionHost>(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    view_w: f32,
    tr: &Translator,
    palette: &ThemePalette,
    actions: &DialogActions<C>,
) -> AnyElement {
    let modal_w = (view_w - 32.0).clamp(380.0, 540.0);
    let info = match snap.update.state {
        UpdateState::Available(info) | UpdateState::ReadyToInstall(info) => Some(info.clone()),
        UpdateState::Downloading(_) | UpdateState::Failed(_) | UpdateState::Unavailable(_) => {
            ui.update_info.clone()
        }
        _ => ui.update_info.clone(),
    };
    let mut content = div().flex().flex_col().gap_2();
    match snap.update.state {
        UpdateState::Available(info) => {
            content = content
                .child(dialog_heading(info, tr, palette))
                .child(dialog_asset_line(info, tr, palette))
                .child(dialog_notes_or_fallback(info, tr, palette))
                .child(action_row(vec![
                    text_button(
                        "rv-update-download",
                        tr.t("update-download-and-install"),
                        ButtonVariant::Active,
                        ButtonLayout::Roomy,
                        palette,
                        UiAction::Dispatch(Command::StartUpdateDownload),
                        actions,
                    ),
                    text_button(
                        "rv-update-release-notes",
                        tr.t("update-release-notes"),
                        ButtonVariant::Default,
                        ButtonLayout::Roomy,
                        palette,
                        UiAction::OpenReleaseUrl(info.release_notes_url.clone()),
                        actions,
                    ),
                    text_button(
                        "rv-update-skip",
                        tr.t("update-skip-version"),
                        ButtonVariant::Default,
                        ButtonLayout::Roomy,
                        palette,
                        UiAction::Dispatch(Command::SkipUpdateVersion(info.version.clone())),
                        actions,
                    ),
                ]));
        }
        UpdateState::Downloading(progress) => {
            if let Some(info) = info.as_ref() {
                content = content
                    .child(dialog_heading(info, tr, palette))
                    .child(dialog_notes_or_fallback(info, tr, palette));
            }
            let percent = download_percent_label(progress.downloaded_bytes, progress.total_bytes);
            let size_line = if progress.total_bytes == 0 {
                tr.t("update-preparing-download")
            } else {
                tr.t_args(
                    "update-download-progress",
                    &[
                        ("percent", FluentValue::from(percent.as_str())),
                        (
                            "downloaded",
                            FluentValue::from(format_bytes_human(progress.downloaded_bytes)),
                        ),
                        (
                            "total",
                            FluentValue::from(format_bytes_human(progress.total_bytes)),
                        ),
                    ],
                )
            };
            content = content
                .child(progress_bar(
                    progress.downloaded_bytes,
                    progress.total_bytes,
                    palette,
                ))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(palette.text_secondary))
                        .child(size_line),
                )
                .child(action_row(vec![text_button(
                    "rv-update-cancel-download",
                    tr.t("update-cancel-download"),
                    ButtonVariant::Default,
                    ButtonLayout::Roomy,
                    palette,
                    UiAction::Dispatch(Command::CancelUpdateDownload),
                    actions,
                )]));
        }
        UpdateState::ReadyToInstall(info) => {
            content = content
                .child(dialog_heading(info, tr, palette))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(palette.accent_text))
                        .child(tr.t_args(
                            "update-ready-to-install",
                            &[("version", FluentValue::from(info.version.as_str()))],
                        )),
                )
                .child(dialog_notes_or_fallback(info, tr, palette))
                .child(action_row(vec![
                    text_button(
                        "rv-update-apply-restart",
                        tr.t("update-restart-and-update"),
                        ButtonVariant::Active,
                        ButtonLayout::Roomy,
                        palette,
                        UiAction::Dispatch(Command::ApplyUpdateAndRestart),
                        actions,
                    ),
                    text_button(
                        "rv-update-later",
                        tr.t("update-later"),
                        ButtonVariant::Default,
                        ButtonLayout::Roomy,
                        palette,
                        UiAction::CloseModal,
                        actions,
                    ),
                ]));
        }
        UpdateState::Failed(err) => {
            if let Some(info) = info.as_ref() {
                content = content
                    .child(dialog_heading(info, tr, palette))
                    .child(dialog_notes_or_fallback(info, tr, palette));
            }
            content = content.child(div().text_xs().text_color(rgb(palette.accent_text)).child(
                tr.t_args(
                    "update-install-failed",
                    &[("error", FluentValue::from(err.as_str()))],
                ),
            ));
            let mut buttons = Vec::new();
            if info.is_some() {
                buttons.push(text_button(
                    "rv-update-retry",
                    tr.t("update-retry-download"),
                    ButtonVariant::Active,
                    ButtonLayout::Roomy,
                    palette,
                    UiAction::Dispatch(Command::StartUpdateDownload),
                    actions,
                ));
            }
            if let Some(info) = info.as_ref() {
                buttons.push(text_button(
                    "rv-update-release-notes",
                    tr.t("update-release-notes"),
                    ButtonVariant::Default,
                    ButtonLayout::Roomy,
                    palette,
                    UiAction::OpenReleaseUrl(info.release_notes_url.clone()),
                    actions,
                ));
            }
            content = content.child(action_row(buttons));
        }
        UpdateState::Checking => {
            content = content.child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_secondary))
                    .child(tr.t("update-status-checking")),
            );
        }
        UpdateState::UpToDate => {
            content = content.child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_secondary))
                    .child(tr.t("update-status-up-to-date-settings")),
            );
        }
        UpdateState::Unavailable(err) => {
            content = content.child(div().text_xs().text_color(rgb(palette.accent_text)).child(
                tr.t_args(
                    "update-status-failed",
                    &[("error", FluentValue::from(err.as_str()))],
                ),
            ));
            content = content.child(action_row(vec![text_button(
                "rv-update-check-again",
                tr.t("update-check-now"),
                ButtonVariant::Default,
                ButtonLayout::Roomy,
                palette,
                UiAction::Dispatch(Command::CheckForUpdates { manual: true }),
                actions,
            )]));
        }
        UpdateState::Idle => {
            content = content.child(action_row(vec![text_button(
                "rv-update-check-now",
                tr.t("update-check-now"),
                ButtonVariant::Active,
                ButtonLayout::Roomy,
                palette,
                UiAction::Dispatch(Command::CheckForUpdates { manual: true }),
                actions,
            )]));
        }
    }

    let card = card("rv-update-modal", modal_w, palette)
        .child(modal_frame::title_bar(
            tr.t("dialog-update-title"),
            Some(close_button(
                "rv-update-close-x",
                icon(UiIcon::X, 12.0, palette.btn_text),
                palette,
                UiAction::CloseModal,
                actions,
            )),
        ))
        .child(content);
    backdrop("rv-update-backdrop", palette, actions, card)
}

fn dialog_heading(info: &UpdateInfo, tr: &Translator, palette: &ThemePalette) -> AnyElement {
    let channel = match info.channel {
        rv_core::UpdateChannel::Stable => tr.t("update-channel-stable"),
        rv_core::UpdateChannel::Preview => tr.t("update-channel-preview"),
    };
    div()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(palette.text_primary))
        .child(tr.t_args(
            "update-dialog-heading",
            &[
                ("version", FluentValue::from(info.version.as_str())),
                ("channel", FluentValue::from(channel)),
            ],
        ))
        .into_any_element()
}

fn dialog_asset_line(info: &UpdateInfo, tr: &Translator, palette: &ThemePalette) -> AnyElement {
    let size = preferred_update_asset(info)
        .map(|asset| format_bytes_human(asset.size))
        .unwrap_or_else(|| tr.t("update-size-unknown"));
    div()
        .text_xs()
        .text_color(rgb(palette.text_secondary))
        .child(tr.t_args("update-dialog-size", &[("size", FluentValue::from(size))]))
        .into_any_element()
}

fn dialog_notes_or_fallback(
    info: &UpdateInfo,
    tr: &Translator,
    palette: &ThemePalette,
) -> AnyElement {
    match &info.notes {
        Some(notes) => render_notes_block(notes, tr, palette),
        None => div()
            .text_xs()
            .text_color(rgb(palette.text_muted))
            .child(tr.t("update-notes-unavailable"))
            .into_any_element(),
    }
}

/// Render the post-upgrade What's New modal using release notes injected by `rv-app`.
pub fn render_whats_new_modal<C: DialogActionHost>(
    ui: &ShellUiState,
    view_w: f32,
    view_h: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<C>,
) -> AnyElement {
    let actions = DialogActions::from_context(cx);
    render_whats_new_view(ui, view_w, view_h, tr, palette, &actions)
}

fn render_whats_new_view<C: DialogActionHost>(
    ui: &ShellUiState,
    view_w: f32,
    view_h: f32,
    tr: &Translator,
    palette: &ThemePalette,
    actions: &DialogActions<C>,
) -> AnyElement {
    let metrics = whats_new_modal_metrics(view_w, view_h);
    let notes = ui.whats_new_notes.clone();
    let subtitle = notes.as_ref().map(|notes| {
        div()
            .flex_shrink_0()
            .text_xs()
            .text_color(rgb(palette.text_secondary))
            .child(tr.t_args(
                "whats-new-subtitle",
                &[("version", FluentValue::from(notes.version.as_str()))],
            ))
            .into_any_element()
    });
    let body = match &notes {
        Some(notes) => render_whats_new_notes_body(notes, metrics.max_body_height, tr, palette),
        None => div()
            .text_xs()
            .text_color(rgb(palette.text_muted))
            .child(tr.t("update-notes-unavailable"))
            .into_any_element(),
    };
    let changelog_url = format!("{APP_REPO_URL}/blob/main/CHANGELOG.md");
    let footer = div()
        .flex_shrink_0()
        .child(action_row(vec![
            text_button(
                "rv-whats-new-ack",
                tr.t("whats-new-got-it"),
                ButtonVariant::Active,
                ButtonLayout::Roomy,
                palette,
                UiAction::DismissWhatsNew,
                actions,
            ),
            text_button(
                "rv-whats-new-changelog",
                tr.t("whats-new-full-changelog"),
                ButtonVariant::Default,
                ButtonLayout::Roomy,
                palette,
                UiAction::OpenReleaseUrl(changelog_url),
                actions,
            ),
        ]))
        .into_any_element();
    let title = notes
        .as_ref()
        .map(|n| {
            tr.t_args(
                "whats-new-title",
                &[("version", FluentValue::from(n.version.as_str()))],
            )
        })
        .unwrap_or_else(|| tr.t("whats-new-title-generic"));
    let card = card("rv-whats-new-modal", metrics.width, palette)
        .max_h(px(metrics.max_card_height))
        .overflow_hidden()
        .child(modal_frame::title_bar(
            title,
            Some(close_button(
                "rv-whats-new-close-x",
                icon(UiIcon::X, 12.0, palette.btn_text),
                palette,
                UiAction::DismissWhatsNew,
                actions,
            )),
        ))
        .children(subtitle)
        .child(body)
        .child(footer);
    backdrop("rv-whats-new-backdrop", palette, actions, card)
}
