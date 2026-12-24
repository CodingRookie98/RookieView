// SPDX-License-Identifier: GPL-3.0-only
//! Shared section heading and grouped-row primitives for modal content.

use gpui::{AnyElement, FontWeight, SharedString, div, prelude::*, rgb};

use crate::theme::ThemePalette;

/// Render a muted group heading above option buttons or checkbox rows.
pub(crate) fn heading(label: impl Into<SharedString>, palette: &ThemePalette) -> AnyElement {
    div()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(palette.text_muted))
        .child(label.into())
        .into_any_element()
}

/// Render a tight wrapping row for segmented option buttons.
pub(crate) fn button_row(children: Vec<AnyElement>) -> AnyElement {
    let mut row = div().flex().flex_row().flex_wrap().gap_1();
    for child in children {
        row = row.child(child);
    }
    row.into_any_element()
}

/// Render a roomy wrapping row for dialog action buttons.
pub(crate) fn action_row(children: Vec<AnyElement>) -> AnyElement {
    let mut row = div().flex().flex_row().flex_wrap().items_center().gap_2();
    for child in children {
        row = row.child(child);
    }
    row.into_any_element()
}
