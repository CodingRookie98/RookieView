// SPDX-License-Identifier: GPL-3.0-only
//! Top-right OSD hints, transient toasts, centered error state, and non-modal update notice bar.

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, MouseButton, div, prelude::*, px, rgb, rgba};
use rv_core::{Command, LoadState, OsdHint, ReadingMode, UpdateChannel, UpdateState, ViewSnapshot};

use super::{action_button, top_chrome_height};
use crate::i18n::Translator;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, UiAction};

pub(super) fn render_osd_and_toast(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    top_visible: bool,
    tr: &Translator,
    palette: &ThemePalette,
) -> Option<AnyElement> {
    let osd_text = snap.osd_hint.map(|hint| format_osd_hint(hint, tr));
    let toast_text = ui.toast_message.clone();
    if osd_text.is_none() && toast_text.is_none() {
        return None;
    }

    let top_offset = top_chrome_height(snap, top_visible) + 12.0;
    let mut stack = div()
        .absolute()
        .top(px(top_offset))
        .right(px(14.0))
        .flex()
        .flex_col()
        .items_end()
        .gap_1();

    if let Some(text) = osd_text {
        stack = stack.child(
            div()
                .px_3()
                .py_1()
                .rounded_full()
                .bg(rgba(0x1d4ed8e6))
                .border_1()
                .border_color(rgb(0x60a5fa))
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(0xffffff))
                .child(text),
        );
    }

    if let Some(toast) = toast_text {
        stack = stack.child(
            div()
                .px_3()
                .py_1()
                .rounded_md()
                .bg(rgba(palette.overlay_rgba))
                .border_1()
                .border_color(rgb(palette.surface_border))
                .text_xs()
                .text_color(rgb(palette.text_primary))
                .child(toast),
        );
    }

    Some(stack.into_any_element())
}

pub(super) fn render_error_state(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
) -> Option<AnyElement> {
    let (message, hint) = if let Some(err) = snap.startup_error {
        (
            tr.t_args("error-open-image", &[("error", FluentValue::from(err))]),
            None,
        )
    } else if let LoadState::Failed { error, .. } = snap.state {
        (
            tr.t_args(
                "error-decode-image",
                &[("error", FluentValue::from(error.to_string()))],
            ),
            Some(tr.t("error-decode-hint")),
        )
    } else {
        return None;
    };

    let mut box_div = div()
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .justify_center()
        .items_center()
        .gap_2()
        .child(
            div()
                .w(px(36.0))
                .h(px(36.0))
                .rounded_full()
                .bg(rgb(0xdc2626))
                .flex()
                .items_center()
                .justify_center()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(0xffffff))
                .child("!"),
        )
        .child(
            div()
                .px_4()
                .text_sm()
                .text_color(rgb(palette.text_primary))
                .child(message),
        );

    if let Some(sub) = hint {
        box_div = box_div.child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(sub),
        );
    }

    Some(box_div.into_any_element())
}

pub(super) fn render_update_notice(
    snap: &ViewSnapshot<'_>,
    top_visible: bool,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> Option<AnyElement> {
    if snap.update_notice_dismissed {
        return None;
    }
    let UpdateState::Available(info) = snap.update_state else {
        return None;
    };

    let top_offset = top_chrome_height(snap, top_visible) + 8.0;
    let url = info.release_notes_url.clone();
    let version = info.version.clone();
    let channel_badge = match info.channel {
        UpdateChannel::Stable => tr.t("update-channel-stable"),
        UpdateChannel::Preview => tr.t("update-channel-preview"),
    };
    let headline = format!(
        "{channel_badge} {}",
        tr.t_args(
            "update-available",
            &[("version", FluentValue::from(version.as_str()))]
        )
    );

    Some(
        div()
            .id("rv-update-notice")
            .occlude()
            .absolute()
            .top(px(top_offset))
            .left(px(0.0))
            .w_full()
            .px_2()
            .flex()
            .justify_center()
            .child(
                div()
                    .max_w_full()
                    .px_3()
                    .py_1()
                    .rounded_lg()
                    .bg(rgb(0x1e3a8a))
                    .border_1()
                    .border_color(rgb(0x3b82f6))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .text_xs()
                    .text_color(rgb(0xffffff))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(headline)
                    .child(action_button(
                        "rv-upd-open",
                        tr.t("update-release-notes"),
                        true,
                        palette,
                        UiAction::OpenReleaseUrl(url),
                        cx,
                    ))
                    .child(action_button(
                        "rv-upd-skip",
                        tr.t("update-skip-version"),
                        false,
                        palette,
                        UiAction::Dispatch(Command::SkipUpdateVersion(version)),
                        cx,
                    ))
                    .child(action_button(
                        "rv-upd-dismiss",
                        tr.t("update-dismiss"),
                        false,
                        palette,
                        UiAction::Dispatch(Command::DismissUpdateNotice),
                        cx,
                    )),
            )
            .into_any_element(),
    )
}

fn format_osd_hint(hint: &OsdHint, tr: &Translator) -> String {
    match hint {
        OsdHint::BoundaryFirst => tr.t("osd-boundary-first"),
        OsdHint::BoundaryLast => tr.t("osd-boundary-last"),
        OsdHint::ZoomPercent(pct) => {
            tr.t_args("osd-zoom", &[("pct", FluentValue::from(pct.to_string()))])
        }
        OsdHint::ReadingModeChanged(mode) => match mode {
            ReadingMode::Single => tr.t("osd-reading-single"),
            ReadingMode::DualLtr { .. } => tr.t("osd-reading-dual-ltr"),
            ReadingMode::DualRtl { .. } => tr.t("osd-reading-dual-rtl"),
        },
        OsdHint::SlideshowStarted(secs) => tr.t_args(
            "osd-slideshow-started",
            &[("secs", FluentValue::from(secs.to_string()))],
        ),
        OsdHint::SlideshowStopped => tr.t("osd-slideshow-stopped"),
        OsdHint::CopiedToFolder(dir) => {
            let name = dir
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| dir.display().to_string());
            tr.t_args("osd-copied-to-folder", &[("name", FluentValue::from(name))])
        }
    }
}
