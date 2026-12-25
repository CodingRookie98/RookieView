// SPDX-License-Identifier: GPL-3.0-only
//! Custom top window titlebar with drag region, truncated title, and window control buttons.

use std::sync::{Arc, OnceLock};

use gpui::{
    AnyElement, Context, Image, ImageFormat, ImageSource, MouseButton, ObjectFit,
    WindowControlArea, div, img, prelude::*, px, rgb,
};
use rv_core::{Command, ViewSnapshot};

use super::ChromeFrameParams;
use crate::icons::{UiIcon, icon};
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::title::format_window_title_localized;
use crate::ui_actions::UiAction;

pub(super) const TITLEBAR_HEIGHT: f32 = 30.0;
pub(super) const MINI_TITLEBAR_HEIGHT: f32 = 24.0;

fn app_icon() -> Arc<Image> {
    static ICON: OnceLock<Arc<Image>> = OnceLock::new();
    Arc::clone(ICON.get_or_init(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!(
                "../../../../assets/icons/hicolor/64x64/apps/io.rookieview.RookieView.png"
            )
            .to_vec(),
        ))
    }))
}

pub(super) fn render_titlebar(
    snap: &ViewSnapshot<'_>,
    params: ChromeFrameParams<'_>,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let height = if snap.chrome.mini_title {
        MINI_TITLEBAR_HEIGHT
    } else {
        TITLEBAR_HEIGHT
    };
    let palette = params.palette;
    let title = format_window_title_localized(snap, params.version, params.translator);
    let max_glyph = if params.is_maximized {
        UiIcon::Copy
    } else {
        UiIcon::Square
    };

    let drag_region = attach_drag_fallback(
        div()
            .id("rv-titlebar-drag")
            .window_control_area(WindowControlArea::Drag)
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap_2()
            .child(
                img(ImageSource::Image(app_icon()))
                    .flex_shrink_0()
                    .size(px(18.0))
                    .object_fit(ObjectFit::Contain),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_xs()
                    .text_color(rgb(palette.titlebar_text))
                    .child(title),
            ),
        params.is_fullscreen,
        cx,
    );

    div()
        .id("rv-titlebar")
        .occlude()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .w(px(params.view_w))
        .h(px(height))
        .px_2()
        .bg(rgb(palette.titlebar_bg))
        .border_b_1()
        .border_color(rgb(palette.titlebar_border))
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
        .child(drag_region)
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap_1()
                .child(win_button(
                    WinButtonSpec {
                        id: "rv-win-fs",
                        glyph: if params.is_fullscreen {
                            UiIcon::Shrink
                        } else {
                            UiIcon::Expand
                        },
                        danger: false,
                        nc_area: None,
                        is_fullscreen: params.is_fullscreen,
                        fallback_action: UiAction::Dispatch(Command::ToggleFullscreen),
                    },
                    palette,
                    cx,
                ))
                .child(win_button(
                    WinButtonSpec {
                        id: "rv-win-min",
                        glyph: UiIcon::Minus,
                        danger: false,
                        nc_area: Some(WindowControlArea::Min),
                        is_fullscreen: params.is_fullscreen,
                        fallback_action: UiAction::MinimizeWindow,
                    },
                    palette,
                    cx,
                ))
                .child(win_button(
                    WinButtonSpec {
                        id: "rv-win-max",
                        glyph: max_glyph,
                        danger: false,
                        nc_area: Some(WindowControlArea::Max),
                        is_fullscreen: params.is_fullscreen,
                        fallback_action: if params.is_fullscreen {
                            UiAction::Dispatch(Command::ExitFullscreen)
                        } else {
                            UiAction::ToggleWindowMaximize
                        },
                    },
                    palette,
                    cx,
                ))
                .child(win_button(
                    WinButtonSpec {
                        id: "rv-win-close",
                        glyph: UiIcon::X,
                        danger: true,
                        nc_area: Some(WindowControlArea::Close),
                        is_fullscreen: params.is_fullscreen,
                        fallback_action: UiAction::Dispatch(Command::CloseApp),
                    },
                    palette,
                    cx,
                )),
        )
        .into_any_element()
}

struct WinButtonSpec {
    id: &'static str,
    glyph: UiIcon,
    danger: bool,
    nc_area: Option<WindowControlArea>,
    is_fullscreen: bool,
    fallback_action: UiAction,
}

fn win_button(
    spec: WinButtonSpec,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> impl IntoElement {
    let hover_bg = if spec.danger {
        rgb(palette.win_close_hover)
    } else {
        rgb(palette.win_btn_hover)
    };
    let mut btn = div()
        .id(spec.id)
        .w(px(26.0))
        .h(px(20.0))
        .rounded_sm()
        .flex()
        .items_center()
        .justify_center()
        .text_color(rgb(palette.win_btn_text))
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(icon(spec.glyph, 14.0, palette.win_btn_text));

    #[cfg(target_os = "windows")]
    if !spec.is_fullscreen
        && let Some(area) = spec.nc_area
    {
        let _ = cx;
        btn = btn.window_control_area(area);
        return btn;
    }

    #[cfg(not(target_os = "windows"))]
    if !spec.is_fullscreen
        && let Some(area) = spec.nc_area
    {
        btn = btn.window_control_area(area);
    }

    let action = spec.fallback_action;
    btn.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
}

#[cfg(target_os = "windows")]
fn attach_drag_fallback(
    region: gpui::Stateful<gpui::Div>,
    is_fullscreen: bool,
    cx: &mut Context<ViewerShell>,
) -> gpui::Stateful<gpui::Div> {
    if !is_fullscreen {
        return region;
    }
    region.on_mouse_down(
        MouseButton::Left,
        cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
            cx.stop_propagation();
            if event.click_count == 2 {
                this.handle_ui_action(UiAction::Dispatch(Command::ExitFullscreen), window, cx);
            }
        }),
    )
}

#[cfg(not(target_os = "windows"))]
fn attach_drag_fallback(
    region: gpui::Stateful<gpui::Div>,
    is_fullscreen: bool,
    cx: &mut Context<ViewerShell>,
) -> gpui::Stateful<gpui::Div> {
    region.on_mouse_down(
        MouseButton::Left,
        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
            cx.stop_propagation();
            if event.click_count == 2 {
                let action = if is_fullscreen {
                    UiAction::Dispatch(Command::ExitFullscreen)
                } else {
                    UiAction::ToggleWindowMaximize
                };
                this.handle_ui_action(action, window, cx);
            } else if !is_fullscreen {
                this.handle_ui_action(UiAction::StartWindowDrag, window, cx);
            }
        }),
    )
}
