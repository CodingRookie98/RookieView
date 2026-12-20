// SPDX-License-Identifier: GPL-3.0-only
//! Unified update dialog, post-upgrade What's New dialog, and embedded bilingual notes.

use std::sync::OnceLock;

use fluent_bundle::FluentValue;
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, SharedString, div, prelude::*, px, rgb, rgba,
};
use rv_core::{
    Command, LocalizedReleaseNotes, UpdateAsset, UpdateInfo, UpdateNotes, UpdateState, ViewSnapshot,
};
use serde::Deserialize;

use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::shell::ViewerShell;
use crate::theme::{APP_REPO_URL, ThemePalette};
use crate::ui_actions::{ShellUiState, UiAction};

/// Compile-time embedded release notes so What's New works fully offline.
pub const EMBEDDED_RELEASE_NOTES_JSON: &str = include_str!("../../../../release-notes/v0.1.3.json");

#[derive(Debug, Clone, Default, Deserialize)]
struct LocalizedNotesDto {
    #[serde(default)]
    added: Vec<String>,
    #[serde(default)]
    changed: Vec<String>,
    #[serde(default)]
    fixed: Vec<String>,
}

impl LocalizedNotesDto {
    fn into_domain(self) -> LocalizedReleaseNotes {
        fn clean(entries: Vec<String>) -> Vec<String> {
            entries
                .into_iter()
                .map(|entry| entry.trim().to_owned())
                .filter(|entry| !entry.is_empty())
                .collect()
        }
        LocalizedReleaseNotes {
            added: clean(self.added),
            changed: clean(self.changed),
            fixed: clean(self.fixed),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct UpdateNotesDto {
    version: String,
    #[serde(default)]
    published_at: String,
    en: LocalizedNotesDto,
    #[serde(rename = "zh-CN")]
    zh_cn: LocalizedNotesDto,
}

/// Parses a `release-notes/vX.Y.Z.json` payload into domain notes.
pub fn parse_update_notes_json(raw: &str) -> Result<UpdateNotes, String> {
    let dto: UpdateNotesDto =
        serde_json::from_str(raw).map_err(|err| format!("invalid release notes JSON: {err}"))?;
    let version = dto.version.trim().to_owned();
    if version.is_empty() {
        return Err("release notes version must not be empty".to_owned());
    }
    let en = dto.en.into_domain();
    let zh_cn = dto.zh_cn.into_domain();
    if en.is_empty() || zh_cn.is_empty() {
        return Err("release notes must include non-empty en and zh-CN entries".to_owned());
    }
    Ok(UpdateNotes {
        version,
        published_at: dto.published_at.trim().to_owned(),
        en,
        zh_cn,
    })
}

/// Returns the offine-embedded bilingual release notes for the current product version.
pub fn embedded_release_notes() -> Option<UpdateNotes> {
    static NOTES: OnceLock<Option<UpdateNotes>> = OnceLock::new();
    NOTES
        .get_or_init(|| parse_update_notes_json(EMBEDDED_RELEASE_NOTES_JSON).ok())
        .clone()
}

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

fn modal_close_button(
    id: impl Into<gpui::ElementId>,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let hover = palette.btn_hover;
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(rgb(palette.btn_bg))
        .text_color(rgb(palette.btn_text))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(icon(UiIcon::X, 12.0, palette.btn_text))
        .into_any_element()
}

fn dialog_button(
    id: impl Into<gpui::ElementId>,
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
    let hover = if primary {
        palette.btn_active_hover
    } else {
        palette.btn_hover
    };
    let text_color = if primary {
        palette.btn_active_text
    } else {
        palette.btn_text
    };
    let border = if primary {
        palette.btn_active_border
    } else {
        palette.btn_border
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
        .hover(move |style| style.bg(rgb(hover)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(label.into())
        .into_any_element()
}

fn button_row(children: Vec<AnyElement>) -> AnyElement {
    let mut row = div().flex().flex_row().flex_wrap().items_center().gap_2();
    for child in children {
        row = row.child(child);
    }
    row.into_any_element()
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
pub fn render_update_dialog(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    view_w: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let modal_w = (view_w - 32.0).clamp(380.0, 540.0);
    let info = match snap.update_state {
        UpdateState::Available(info) | UpdateState::ReadyToInstall(info) => Some(info.clone()),
        UpdateState::Downloading(_) | UpdateState::Failed(_) | UpdateState::Unavailable(_) => {
            ui.update_info.clone()
        }
        _ => ui.update_info.clone(),
    };
    let mut content = div().flex().flex_col().gap_2();
    match snap.update_state {
        UpdateState::Available(info) => {
            content = content
                .child(dialog_heading(info, tr, palette))
                .child(dialog_asset_line(info, tr, palette))
                .child(dialog_notes_or_fallback(info, tr, palette))
                .child(button_row(vec![
                    dialog_button(
                        "rv-update-download",
                        tr.t("update-download-and-install"),
                        true,
                        palette,
                        UiAction::Dispatch(Command::StartUpdateDownload),
                        cx,
                    ),
                    dialog_button(
                        "rv-update-release-notes",
                        tr.t("update-release-notes"),
                        false,
                        palette,
                        UiAction::OpenReleaseUrl(info.release_notes_url.clone()),
                        cx,
                    ),
                    dialog_button(
                        "rv-update-skip",
                        tr.t("update-skip-version"),
                        false,
                        palette,
                        UiAction::Dispatch(Command::SkipUpdateVersion(info.version.clone())),
                        cx,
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
                .child(button_row(vec![dialog_button(
                    "rv-update-cancel-download",
                    tr.t("update-cancel-download"),
                    false,
                    palette,
                    UiAction::Dispatch(Command::CancelUpdateDownload),
                    cx,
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
                .child(button_row(vec![
                    dialog_button(
                        "rv-update-apply-restart",
                        tr.t("update-restart-and-update"),
                        true,
                        palette,
                        UiAction::Dispatch(Command::ApplyUpdateAndRestart),
                        cx,
                    ),
                    dialog_button(
                        "rv-update-later",
                        tr.t("update-later"),
                        false,
                        palette,
                        UiAction::CloseModal,
                        cx,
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
                buttons.push(dialog_button(
                    "rv-update-retry",
                    tr.t("update-retry-download"),
                    true,
                    palette,
                    UiAction::Dispatch(Command::StartUpdateDownload),
                    cx,
                ));
            }
            if let Some(info) = info.as_ref() {
                buttons.push(dialog_button(
                    "rv-update-release-notes",
                    tr.t("update-release-notes"),
                    false,
                    palette,
                    UiAction::OpenReleaseUrl(info.release_notes_url.clone()),
                    cx,
                ));
            }
            content = content.child(button_row(buttons));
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
            content = content.child(button_row(vec![dialog_button(
                "rv-update-check-again",
                tr.t("update-check-now"),
                false,
                palette,
                UiAction::Dispatch(Command::CheckForUpdates { manual: true }),
                cx,
            )]));
        }
        UpdateState::Idle => {
            content = content.child(button_row(vec![dialog_button(
                "rv-update-check-now",
                tr.t("update-check-now"),
                true,
                palette,
                UiAction::Dispatch(Command::CheckForUpdates { manual: true }),
                cx,
            )]));
        }
    }

    div()
        .id("rv-update-backdrop")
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
                .id("rv-update-modal")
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
                                .child(tr.t("dialog-update-title")),
                        )
                        .child(modal_close_button(
                            "rv-update-close-x",
                            palette,
                            UiAction::CloseModal,
                            cx,
                        )),
                )
                .child(content),
        )
        .into_any_element()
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

/// Render the post-upgrade What's New modal using offline embedded notes.
pub fn render_whats_new_modal(
    ui: &ShellUiState,
    view_w: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let modal_w = (view_w - 32.0).clamp(360.0, 520.0);
    let notes = ui.whats_new_notes.clone().or_else(embedded_release_notes);
    let mut content = div().flex().flex_col().gap_2();
    if let Some(notes) = &notes {
        content = content
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_secondary))
                    .child(tr.t_args(
                        "whats-new-subtitle",
                        &[("version", FluentValue::from(notes.version.as_str()))],
                    )),
            )
            .child(render_notes_block(notes, tr, palette));
    } else {
        content = content.child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("update-notes-unavailable")),
        );
    }
    let changelog_url = format!("{APP_REPO_URL}/blob/main/CHANGELOG.md");
    content = content.child(button_row(vec![
        dialog_button(
            "rv-whats-new-ack",
            tr.t("whats-new-got-it"),
            true,
            palette,
            UiAction::DismissWhatsNew,
            cx,
        ),
        dialog_button(
            "rv-whats-new-changelog",
            tr.t("whats-new-full-changelog"),
            false,
            palette,
            UiAction::OpenReleaseUrl(changelog_url),
            cx,
        ),
    ]));
    let title = notes
        .as_ref()
        .map(|n| {
            tr.t_args(
                "whats-new-title",
                &[("version", FluentValue::from(n.version.as_str()))],
            )
        })
        .unwrap_or_else(|| tr.t("whats-new-title-generic"));
    div()
        .id("rv-whats-new-backdrop")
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
                .id("rv-whats-new-modal")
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
                                .child(title),
                        )
                        .child(modal_close_button(
                            "rv-whats-new-close-x",
                            palette,
                            UiAction::DismissWhatsNew,
                            cx,
                        )),
                )
                .child(content),
        )
        .into_any_element()
}
