// SPDX-License-Identifier: GPL-3.0-only
//! Transparency backdrop (persisted) and isolated RGBA channel view (session-only) sections
//! rendered inside the Image & Display panel without pushing `panel_image.rs` past 700 lines.

use gpui::{AnyElement, Context, div, prelude::*};
use rv_core::{ColorChannelView, Command, TransparencyBgMode, ViewSnapshot};

use super::super::action_button;
use super::super::panel_controls::{button_row, section_label};
use crate::i18n::Translator;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

/// Persisted transparency backdrop modes in display order.
pub const TRANSPARENCY_BG_OPTIONS: [(TransparencyBgMode, &str, &str); 4] = [
    (
        TransparencyBgMode::Checkerboard,
        "rv-img-bg-checker",
        "panel-bg-checkerboard",
    ),
    (
        TransparencyBgMode::Black,
        "rv-img-bg-black",
        "panel-bg-black",
    ),
    (
        TransparencyBgMode::White,
        "rv-img-bg-white",
        "panel-bg-white",
    ),
    (
        TransparencyBgMode::ThemeBg,
        "rv-img-bg-theme",
        "panel-bg-theme",
    ),
];

/// Session-only RGBA channel view options in display order.
pub const CHANNEL_VIEW_OPTIONS: [(ColorChannelView, &str, &str); 5] = [
    (ColorChannelView::Rgb, "rv-img-ch-rgb", "panel-channel-rgb"),
    (ColorChannelView::Red, "rv-img-ch-r", "panel-channel-r"),
    (ColorChannelView::Green, "rv-img-ch-g", "panel-channel-g"),
    (ColorChannelView::Blue, "rv-img-ch-b", "panel-channel-b"),
    (ColorChannelView::Alpha, "rv-img-ch-a", "panel-channel-a"),
];

/// Render the persisted transparency backdrop selector and session-only RGBA channel selector.
pub(super) fn render_backdrop_and_channel_sections(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let bg_buttons = TRANSPARENCY_BG_OPTIONS
        .iter()
        .map(|(mode, id, key)| {
            action_button(
                *id,
                tr.t(key),
                snap.config.transparency_bg_mode == *mode,
                palette,
                UiAction::Dispatch(Command::SetTransparencyBgMode(*mode)),
                cx,
            )
        })
        .collect();
    let mut channel_buttons: Vec<AnyElement> = CHANNEL_VIEW_OPTIONS
        .iter()
        .map(|(view, id, key)| {
            action_button(
                *id,
                tr.t(key),
                snap.effects.channel_view == *view,
                palette,
                UiAction::Dispatch(Command::SetColorChannelView(*view)),
                cx,
            )
        })
        .collect();
    if !snap.effects.channel_view.is_rgb() {
        channel_buttons.push(action_button(
            "rv-img-ch-reset",
            tr.t("panel-channel-reset"),
            false,
            palette,
            UiAction::Dispatch(Command::ResetColorChannelView),
            cx,
        ));
    }
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(section_label(
            tr.t("panel-section-transparency-bg"),
            palette,
        ))
        .child(button_row(bg_buttons))
        .child(section_label(tr.t("panel-section-channel-view"), palette))
        .child(button_row(channel_buttons))
        .into_any_element()
}
