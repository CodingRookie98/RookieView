// SPDX-License-Identifier: GPL-3.0-only
//! Bottom centered floating hover control pill bar (`130px` zone + `150ms` leave grace).

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, MouseButton, div, prelude::*, px, rgb, rgba};
use rv_core::{Command, ViewSnapshot};

use super::{action_button, icon_action_button};
use crate::i18n::Translator;
use crate::icons::UiIcon;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{UiAction, UiModalKind};

/// Horizontal inset of the scrubber track from each window edge.
pub const SCRUBBER_SIDE_MARGIN: f32 = 24.0;
/// Height of the visible scrubber track.
pub const SCRUBBER_TRACK_HEIGHT: f32 = 6.0;
/// Distance from the bottom window edge to the bottom of the scrubber track.
pub const SCRUBBER_BOTTOM_OFFSET: f32 = 68.0;
/// Extra pointer hit padding above and below the visible scrubber track.
pub const SCRUBBER_HIT_PADDING: f32 = 8.0;

/// Map a window-space x coordinate to a scrubber list index in `0..len`.
pub fn scrubber_index_from_x(
    x: f32,
    track_left: f32,
    track_width: f32,
    len: usize,
) -> Option<usize> {
    if len == 0
        || !x.is_finite()
        || !track_left.is_finite()
        || !track_width.is_finite()
        || track_width <= 0.0
    {
        return None;
    }
    if len == 1 {
        return Some(0);
    }
    let fraction = ((x - track_left) / track_width).clamp(0.0, 1.0);
    let rounded = (fraction * (len - 1) as f32).round();
    Some((rounded as usize).min(len - 1))
}

/// Progress fill fraction for the scrubber at `current_index` in a list of `len`.
///
/// Uses the same `0..=(len - 1)` index scale as [`scrubber_index_from_x`] so the right
/// edge of the rendered fill maps back to `current_index`.
pub fn scrubber_fill_fraction(current_index: usize, len: usize) -> f32 {
    if len <= 1 {
        return 0.0;
    }
    (current_index as f32 / (len - 1) as f32).clamp(0.0, 1.0)
}

/// Return the index to dispatch only when it differs from the last dispatched index.
pub fn scrubber_jump_needed(last_dispatched: Option<usize>, target_index: usize) -> Option<usize> {
    (last_dispatched != Some(target_index)).then_some(target_index)
}

/// Whether window-space `(x, y)` falls inside the scrubber track hit band.
pub fn scrubber_hit_test(x: f32, y: f32, view_w: f32, view_h: f32) -> bool {
    if !x.is_finite() || !y.is_finite() || !view_w.is_finite() || !view_h.is_finite() {
        return false;
    }
    let track_width = view_w - 2.0 * SCRUBBER_SIDE_MARGIN;
    if track_width <= 0.0 {
        return false;
    }
    let within_x = (SCRUBBER_SIDE_MARGIN..=SCRUBBER_SIDE_MARGIN + track_width).contains(&x);
    let from_bottom = view_h - y;
    let within_y = (SCRUBBER_BOTTOM_OFFSET - SCRUBBER_HIT_PADDING
        ..=SCRUBBER_BOTTOM_OFFSET + SCRUBBER_TRACK_HEIGHT + SCRUBBER_HIT_PADDING)
        .contains(&from_bottom);
    within_x && within_y
}

/// Render the horizontal scrubber track above the bottom hover bar when a multi-image list
/// is active and the bottom bar is visible.
pub(super) fn render_scrubber(
    snap: &ViewSnapshot<'_>,
    view_w: f32,
    palette: &ThemePalette,
) -> Option<AnyElement> {
    let len = snap.document.files.len();
    if len <= 1 || !view_w.is_finite() {
        return None;
    }
    let track_width = view_w - 2.0 * SCRUBBER_SIDE_MARGIN;
    if track_width <= 0.0 {
        return None;
    }
    let fill_width = (track_width
        * scrubber_fill_fraction(snap.document.current_index.unwrap_or(0), len))
    .clamp(0.0, track_width);
    Some(
        div()
            .id("rv-scrubber")
            .absolute()
            .left(px(SCRUBBER_SIDE_MARGIN))
            .bottom(px(SCRUBBER_BOTTOM_OFFSET))
            .w(px(track_width))
            .h(px(SCRUBBER_TRACK_HEIGHT))
            .rounded_full()
            .bg(rgb(palette.progress_track_bg))
            .overflow_hidden()
            .child(
                div()
                    .id("rv-scrubber-fill")
                    .h_full()
                    .w(px(fill_width))
                    .rounded_full()
                    .bg(rgb(palette.progress_fill_bg)),
            )
            .into_any_element(),
    )
}

pub(super) fn render_hover_bar(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let zoom = snap.viewport.zoom();
    let zoom_pct = (zoom * 100.0).round() as u32;
    let zoom_out_target = (zoom / 1.15).clamp(0.05, 120.0);
    let zoom_in_target = (zoom * 1.15).clamp(0.05, 120.0);

    div()
        .id("rv-hover-bar-anchor")
        .absolute()
        .bottom(px(20.0))
        .left(px(0.0))
        .w_full()
        .flex()
        .justify_center()
        .child(
            div()
                .id("rv-hover-bar")
                .occlude()
                .max_w(px(980.0))
                .px_3()
                .py_2()
                .rounded_full()
                .bg(rgba(palette.hover_bar_rgba))
                .border_1()
                .border_color(rgb(palette.surface_border))
                .shadow_lg()
                .overflow_hidden()
                .flex()
                .items_center()
                .gap_2()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
                .on_hover(cx.listener(|this, hovered: &bool, _window, cx| {
                    this.set_hover_bar_hovered(*hovered, cx);
                }))
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(action_button(
                            "rv-hb-open",
                            tr.t("hover-open"),
                            false,
                            palette,
                            UiAction::Dispatch(Command::RequestOpenFileDialog),
                            cx,
                        ))
                        .child(action_button(
                            "rv-hb-select",
                            tr.t("hover-select"),
                            false,
                            palette,
                            UiAction::OpenModal(UiModalKind::FileNavigator),
                            cx,
                        )),
                )
                .child(sep(palette))
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(icon_action_button(
                            "rv-hb-zout",
                            UiIcon::Minus,
                            14.0,
                            false,
                            palette,
                            UiAction::Dispatch(Command::ViewZoomTo(zoom_out_target)),
                            cx,
                        ))
                        .child(action_button(
                            "rv-hb-1to1",
                            "1:1",
                            (zoom - 1.0).abs() < 0.01,
                            palette,
                            UiAction::Dispatch(Command::ViewActualSize),
                            cx,
                        ))
                        .child(icon_action_button(
                            "rv-hb-zin",
                            UiIcon::Plus,
                            14.0,
                            false,
                            palette,
                            UiAction::Dispatch(Command::ViewZoomTo(zoom_in_target)),
                            cx,
                        )),
                )
                .child(sep(palette))
                .child(icon_action_button(
                    "rv-hb-rotate",
                    UiIcon::RotateCw,
                    14.0,
                    false,
                    palette,
                    UiAction::Dispatch(Command::RotateCw),
                    cx,
                ))
                .child(sep(palette))
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(icon_action_button(
                            "rv-hb-prev",
                            UiIcon::ChevronLeft,
                            14.0,
                            false,
                            palette,
                            UiAction::Dispatch(Command::NavPrev),
                            cx,
                        ))
                        .child(icon_action_button(
                            "rv-hb-next",
                            UiIcon::ChevronRight,
                            14.0,
                            false,
                            palette,
                            UiAction::Dispatch(Command::NavNext),
                            cx,
                        )),
                )
                .child(sep(palette))
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(icon_action_button(
                            "rv-hb-preset-down",
                            UiIcon::Minus,
                            14.0,
                            false,
                            palette,
                            UiAction::Dispatch(Command::ViewZoomTo(zoom_out_target)),
                            cx,
                        ))
                        .child(action_button(
                            "rv-hb-preset-pct",
                            tr.t_args(
                                "hover-zoom-pct",
                                &[("pct", FluentValue::from(zoom_pct.to_string()))],
                            ),
                            false,
                            palette,
                            UiAction::Dispatch(Command::ViewFit),
                            cx,
                        ))
                        .child(icon_action_button(
                            "rv-hb-preset-up",
                            UiIcon::Plus,
                            14.0,
                            false,
                            palette,
                            UiAction::Dispatch(Command::ViewZoomTo(zoom_in_target)),
                            cx,
                        )),
                )
                .child(sep(palette))
                .child(action_button(
                    "rv-hb-lock",
                    if snap.chrome.lock_hover_bar {
                        tr.t("hover-locked")
                    } else {
                        tr.t("hover-lock")
                    },
                    snap.chrome.lock_hover_bar,
                    palette,
                    UiAction::Dispatch(Command::ToggleLockHoverBar),
                    cx,
                )),
        )
        .into_any_element()
}

fn sep(palette: &ThemePalette) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .w(px(1.0))
        .h(px(16.0))
        .bg(rgb(palette.surface_divider))
}
