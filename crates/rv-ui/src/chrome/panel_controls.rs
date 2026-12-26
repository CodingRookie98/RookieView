// SPDX-License-Identifier: GPL-3.0-only
//! Compact shared controls for the v0.3.0 Image and Zoom top-bar panels.

use gpui::{AnyElement, Context, FontWeight, MouseButton, SharedString, div, prelude::*, px, rgb};

use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

/// Small muted section heading used to divide dense top-panel controls.
pub(super) fn section_label(label: impl Into<SharedString>, palette: &ThemePalette) -> AnyElement {
    div()
        .text_color(rgb(palette.text_muted))
        .font_weight(FontWeight::MEDIUM)
        .child(label.into())
        .into_any_element()
}

/// Wrap a list of controls in a wrapping row that never overflows the panel width.
pub(super) fn button_row(children: Vec<AnyElement>) -> AnyElement {
    let mut row = div().flex().flex_wrap().gap_1();
    for child in children {
        row = row.child(child);
    }
    row.into_any_element()
}

/// Render a compact clickable segmented track (visual progress fill + per-segment click targets).
pub(super) fn segmented_track(
    id_prefix: &str,
    total: usize,
    filled: usize,
    targets: Vec<UiAction>,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let mut track = div()
        .id(SharedString::from(format!("{id_prefix}-track")))
        .flex()
        .items_center()
        .gap(px(2.0))
        .h(px(8.0))
        .w_full();
    for (idx, target) in targets.into_iter().enumerate().take(total) {
        let background = if idx < filled {
            palette.progress_fill_bg
        } else {
            palette.progress_track_bg
        };
        let mut segment = div()
            .id(SharedString::from(format!("{id_prefix}-seg-{idx}")))
            .flex_1()
            .h(px(6.0))
            .rounded_sm()
            .bg(rgb(background))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation());
        segment = segment.on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(target.clone(), window, cx);
        }));
        track = track.child(segment);
    }
    track.into_any_element()
}
