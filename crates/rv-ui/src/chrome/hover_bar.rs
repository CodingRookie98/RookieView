// SPDX-License-Identifier: GPL-3.0-only
//! Bottom centered floating hover control pill bar (`130px` zone + `150ms` leave grace).

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, MouseButton, div, prelude::*, px, rgb, rgba};
use rv_core::{Command, ViewSnapshot};

use super::action_button;
use crate::i18n::Translator;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{UiAction, UiModalKind};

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
                        .child(action_button(
                            "rv-hb-zout",
                            "－",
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
                        .child(action_button(
                            "rv-hb-zin",
                            "＋",
                            false,
                            palette,
                            UiAction::Dispatch(Command::ViewZoomTo(zoom_in_target)),
                            cx,
                        )),
                )
                .child(sep(palette))
                .child(action_button(
                    "rv-hb-rotate",
                    "↻",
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
                        .child(action_button(
                            "rv-hb-prev",
                            "◀",
                            false,
                            palette,
                            UiAction::Dispatch(Command::NavPrev),
                            cx,
                        ))
                        .child(action_button(
                            "rv-hb-next",
                            "▶",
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
                        .child(action_button(
                            "rv-hb-preset-down",
                            "-",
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
                        .child(action_button(
                            "rv-hb-preset-up",
                            "+",
                            false,
                            palette,
                            UiAction::Dispatch(Command::ViewZoomTo(zoom_in_target)),
                            cx,
                        )),
                )
                .child(sep(palette))
                .child(action_button(
                    "rv-hb-lock",
                    if snap.lock_hover_bar {
                        tr.t("hover-locked")
                    } else {
                        tr.t("hover-lock")
                    },
                    snap.lock_hover_bar,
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
