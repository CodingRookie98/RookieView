// SPDX-License-Identifier: GPL-3.0-only
//! Top-right OSD hints, transient toasts, centered error state, and non-modal update notice bar.

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, MouseButton, div, prelude::*, px, rgb, rgba};
use rv_core::{
    ColorManagementMode, Command, LoadState, OsdHint, ReadingMode, SlideshowTransition,
    UpdateChannel, UpdateState, ViewSnapshot,
};

use super::{action_button, top_chrome_height};
use crate::error_format::format_image_error;
use crate::i18n::Translator;
use crate::modes::{SLIDESHOW_BADGE_HEIGHT, SLIDESHOW_BADGE_TOP, slideshow_badge_visible};
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, UiAction, UiModalKind};

/// Viewport width at or below which the update notice may overlap the EXIF overlay.
pub const UPDATE_NOTICE_NARROW_WIDTH: f32 = 640.0;
/// Vertical gap between the top chrome and the update notice.
pub const UPDATE_NOTICE_TOP_GAP: f32 = 8.0;
/// Vertical gap (px) between the top chrome and the transient OSD/toast stack.
pub const OSD_TOP_GAP: f32 = 12.0;
/// Vertical gap (px) between a visible slideshow badge and the transient OSD/toast stack.
pub const OSD_BELOW_BADGE_GAP: f32 = 8.0;
const UPDATE_NOTICE_VERTICAL_PADDING: f32 = 4.0;
const UPDATE_NOTICE_BORDER_WIDTH: f32 = 1.0;
const UPDATE_NOTICE_HORIZONTAL_PADDING: f32 = 8.0 + 12.0;
const UPDATE_NOTICE_ROW_HEIGHT: f32 = 28.0;
const UPDATE_NOTICE_ROW_GAP: f32 = 8.0;
const UPDATE_NOTICE_ITEM_GAP: f32 = 8.0;
const UPDATE_NOTICE_HEADLINE_WIDTH: f32 = 280.0;
const UPDATE_NOTICE_BUTTON_WIDTHS: [f32; 3] = [110.0, 105.0, 75.0];
const UPDATE_NOTICE_MAX_ROWS: f32 = 5.0;
const UPDATE_NOTICE_WIDEST_BOX: f32 = 620.0;
const EXIF_OVERLAY_RIGHT_EDGE: f32 = 12.0 + 270.0;
const TOP_BANNER_EXIF_BREAKPOINT: f32 = UPDATE_NOTICE_WIDEST_BOX + 2.0 * EXIF_OVERLAY_RIGHT_EDGE;
const WHATS_NEW_HEADLINE_WIDTH: f32 = 320.0;
const WHATS_NEW_BUTTON_WIDTHS: [f32; 2] = [105.0, 75.0];
const WHATS_NEW_MAX_ROWS: f32 = 4.0;

/// Whether the non-modal update notice is currently rendered for `snap`.
pub fn update_notice_visible(snap: &ViewSnapshot<'_>) -> bool {
    !snap.update.notice_dismissed && matches!(snap.update.state, UpdateState::Available(_))
}

/// Whether the non-blocking post-upgrade What's New banner should be rendered.
pub fn whats_new_banner_visible(ui: &ShellUiState) -> bool {
    ui.whats_new_banner_visible && ui.whats_new_notes.is_some()
}

/// Conservative height reserved for the wrap-capable update notice at `view_w`.
///
/// Derived from `render_update_notice` layout constants (`px_2` outer padding, `px_3` + 1px
/// border inner box, `py_1` vertical padding, `gap_2` wrapped row gap, and `text_xs` rows).
pub fn update_notice_reserved_height(view_w: f32) -> f32 {
    let width = if view_w.is_finite() && view_w > 0.0 {
        view_w
    } else {
        0.0
    };
    let horizontal_chrome = 2.0 * (UPDATE_NOTICE_HORIZONTAL_PADDING + UPDATE_NOTICE_BORDER_WIDTH);
    let content_width = (width - horizontal_chrome).max(1.0);
    let mut rows = 1.0_f32;
    let mut row_used = 0.0_f32;
    let mut extra_wrapped_rows = 0.0_f32;
    let items = std::iter::once(UPDATE_NOTICE_HEADLINE_WIDTH).chain(UPDATE_NOTICE_BUTTON_WIDTHS);
    for item_width in items {
        extra_wrapped_rows += (item_width / content_width).ceil().max(1.0) - 1.0;
        if row_used > 0.0 && row_used + UPDATE_NOTICE_ITEM_GAP + item_width > content_width {
            rows += 1.0;
            row_used = item_width;
        } else {
            if row_used > 0.0 {
                row_used += UPDATE_NOTICE_ITEM_GAP;
            }
            row_used += item_width;
        }
    }
    let total_rows = (rows + extra_wrapped_rows).clamp(1.0, UPDATE_NOTICE_MAX_ROWS);
    let box_chrome = 2.0 * (UPDATE_NOTICE_VERTICAL_PADDING + UPDATE_NOTICE_BORDER_WIDTH);
    box_chrome + total_rows * UPDATE_NOTICE_ROW_HEIGHT + (total_rows - 1.0) * UPDATE_NOTICE_ROW_GAP
}

/// Extra top offset (px) needed to keep the EXIF overlay clear of a visible update notice.
pub fn update_notice_exif_clearance(view_w: f32, notice_visible: bool) -> f32 {
    if !notice_visible {
        return 0.0;
    }
    if !view_w.is_finite() || view_w > UPDATE_NOTICE_NARROW_WIDTH {
        return 0.0;
    }
    update_notice_reserved_height(view_w)
}

fn whats_new_reserved_height(view_w: f32) -> f32 {
    let width = if view_w.is_finite() && view_w > 0.0 {
        view_w
    } else {
        0.0
    };
    let horizontal_chrome = 2.0 * (UPDATE_NOTICE_HORIZONTAL_PADDING + UPDATE_NOTICE_BORDER_WIDTH);
    let content_width = (width - horizontal_chrome).max(1.0);
    let mut rows = 1.0_f32;
    let mut row_used = 0.0_f32;
    let mut extra_wrapped_rows = 0.0_f32;
    let items = std::iter::once(WHATS_NEW_HEADLINE_WIDTH).chain(WHATS_NEW_BUTTON_WIDTHS);
    for item_width in items {
        extra_wrapped_rows += (item_width / content_width).ceil().max(1.0) - 1.0;
        if row_used > 0.0 && row_used + UPDATE_NOTICE_ITEM_GAP + item_width > content_width {
            rows += 1.0;
            row_used = item_width;
        } else {
            if row_used > 0.0 {
                row_used += UPDATE_NOTICE_ITEM_GAP;
            }
            row_used += item_width;
        }
    }
    let total_rows = (rows + extra_wrapped_rows).clamp(1.0, WHATS_NEW_MAX_ROWS);
    let box_chrome = 2.0 * (UPDATE_NOTICE_VERTICAL_PADDING + UPDATE_NOTICE_BORDER_WIDTH);
    box_chrome + total_rows * UPDATE_NOTICE_ROW_HEIGHT + (total_rows - 1.0) * UPDATE_NOTICE_ROW_GAP
}

/// Conservative top offset keeping the EXIF card below visible update/What's New banners.
pub fn top_banner_exif_clearance(
    view_w: f32,
    notice_visible: bool,
    whats_new_visible: bool,
) -> f32 {
    if !view_w.is_finite() || view_w >= TOP_BANNER_EXIF_BREAKPOINT {
        return 0.0;
    }
    let notice_height = if notice_visible {
        update_notice_reserved_height(view_w)
    } else {
        0.0
    };
    let whats_new_height = if whats_new_visible {
        whats_new_reserved_height(view_w)
    } else {
        0.0
    };
    notice_height + whats_new_height
}

/// Right inset keeping the top-right OSD/toast stack clear of an open top panel.
pub fn osd_toast_right_inset(panel_open: bool, view_w: f32) -> f32 {
    if panel_open && view_w.is_finite() && view_w >= 520.0 {
        324.0
    } else {
        14.0
    }
}

/// Top offset (px) for the transient OSD/toast stack, clearing the persistent slideshow badge.
///
/// With the badge hidden this keeps the legacy `top chrome + OSD_TOP_GAP`. With the badge
/// visible the stack starts at least below the badge (`SLIDESHOW_BADGE_TOP + height + gap`),
/// so the two never overlap.
pub fn osd_top_offset_px(chrome_height: f32, slideshow_badge_visible: bool) -> f32 {
    let below_chrome = chrome_height.max(0.0) + OSD_TOP_GAP;
    if !slideshow_badge_visible {
        return below_chrome;
    }
    below_chrome.max(SLIDESHOW_BADGE_TOP + SLIDESHOW_BADGE_HEIGHT + OSD_BELOW_BADGE_GAP)
}

pub(super) fn render_osd_and_toast(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    top_visible: bool,
    view_w: f32,
    panel_open: bool,
    tr: &Translator,
    palette: &ThemePalette,
) -> Option<AnyElement> {
    let osd_text = snap.osd_hint.map(|hint| format_osd_hint(hint, tr));
    let toast_text = ui.toast_message.clone();
    if osd_text.is_none() && toast_text.is_none() {
        return None;
    }

    let badge_visible = slideshow_badge_visible(snap, panel_open);
    let top_offset = osd_top_offset_px(top_chrome_height(snap, top_visible), badge_visible);
    let narrow_panel = panel_open && view_w.is_finite() && view_w < 520.0;
    let mut stack = if narrow_panel {
        div()
            .absolute()
            .bottom(px(14.0))
            .left(px(12.0))
            .right(px(12.0))
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
    } else {
        div()
            .absolute()
            .top(px(top_offset))
            .right(px(osd_toast_right_inset(panel_open, view_w)))
            .flex()
            .flex_col()
            .items_end()
            .gap_1()
    };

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
            format_image_error(error, tr),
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
    if !update_notice_visible(snap) {
        return None;
    }
    let UpdateState::Available(info) = snap.update.state else {
        return None;
    };

    let top_offset = top_chrome_height(snap, top_visible) + UPDATE_NOTICE_TOP_GAP;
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
                        tr.t("update-view-details"),
                        true,
                        palette,
                        UiAction::OpenModal(UiModalKind::Update),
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

pub(super) fn render_whats_new_banner(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    top_visible: bool,
    view_w: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> Option<AnyElement> {
    if !whats_new_banner_visible(ui) {
        return None;
    }
    let notes = ui.whats_new_notes.as_ref()?;
    let version = notes.version.clone();
    let mut top_offset = top_chrome_height(snap, top_visible) + UPDATE_NOTICE_TOP_GAP;
    if update_notice_visible(snap) {
        top_offset += update_notice_reserved_height(view_w);
    }
    let headline = tr.t_args(
        "whats-new-banner",
        &[("version", FluentValue::from(version.as_str()))],
    );
    Some(
        div()
            .id("rv-whats-new-banner")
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
                    .bg(rgb(0x14532d))
                    .border_1()
                    .border_color(rgb(0x22c55e))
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
                        "rv-whats-new-view",
                        tr.t("whats-new-view-changes"),
                        true,
                        palette,
                        UiAction::OpenModal(UiModalKind::WhatsNew),
                        cx,
                    ))
                    .child(action_button(
                        "rv-whats-new-dismiss",
                        tr.t("whats-new-dismiss"),
                        false,
                        palette,
                        UiAction::DismissWhatsNew,
                        cx,
                    )),
            )
            .into_any_element(),
    )
}

/// Format an [`OsdHint`] into the active locale for the non-intrusive canvas OSD.
pub fn format_osd_hint(hint: &OsdHint, tr: &Translator) -> String {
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
        OsdHint::ColorManagementModeChanged(mode) => match mode {
            ColorManagementMode::Off => tr.t("osd-color-mode-off"),
            ColorManagementMode::Srgb => tr.t("osd-color-mode-srgb"),
            ColorManagementMode::Monitor => tr.t("osd-color-mode-monitor"),
        },
        OsdHint::FixZoomLevelChanged(true) => tr.t("osd-fix-zoom-on"),
        OsdHint::FixZoomLevelChanged(false) => tr.t("osd-fix-zoom-off"),
        OsdHint::SlideshowRepeatChanged(true) => tr.t("osd-slideshow-repeat-on"),
        OsdHint::SlideshowRepeatChanged(false) => tr.t("osd-slideshow-repeat-off"),
        OsdHint::SlideshowShuffleChanged(true) => tr.t("osd-slideshow-shuffle-on"),
        OsdHint::SlideshowShuffleChanged(false) => tr.t("osd-slideshow-shuffle-off"),
        OsdHint::SlideshowTransitionChanged(transition) => match transition {
            SlideshowTransition::None => tr.t("osd-slideshow-transition-none"),
            SlideshowTransition::Fade => tr.t("osd-slideshow-transition-fade"),
            SlideshowTransition::Slide => tr.t("osd-slideshow-transition-slide"),
            SlideshowTransition::Flip => tr.t("osd-slideshow-transition-flip"),
        },
    }
}
