// SPDX-License-Identifier: GPL-3.0-only
//! Shared modal frame: dimmed backdrop, click-outside close, elevated card, and title bar.

use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, MouseButton, SharedString, Stateful, div,
    prelude::*, px, rgb, rgba,
};

use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;
use crate::widgets::button::{ButtonLayout, ButtonVariant, icon_button};

/// Render a dimmed full-window backdrop; clicking outside the card closes the active modal.
pub(crate) fn backdrop(
    id: &'static str,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
    child: impl IntoElement,
) -> AnyElement {
    div()
        .id(id)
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
        .child(child)
        .into_any_element()
}

/// Render the elevated modal card shell; callers add sizing, content, and footer children.
pub(crate) fn card(
    id: &'static str,
    width: f32,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> Stateful<Div> {
    div()
        .id(id)
        .occlude()
        .w(px(width))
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
}

/// Render a modal title row with an optional trailing close button.
pub(crate) fn title_bar(
    title: impl Into<SharedString>,
    close_button: Option<AnyElement>,
) -> AnyElement {
    let mut row = div()
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .flex_shrink_0()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.into()),
        );
    if let Some(close_button) = close_button {
        row = row.child(close_button);
    }
    row.into_any_element()
}

/// Build the shared compact icon button used to dismiss a modal.
pub(crate) fn close_button(
    id: &'static str,
    glyph: impl IntoElement,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    icon_button(
        id,
        glyph,
        ButtonVariant::Default,
        ButtonLayout::Compact,
        palette,
        action,
        cx,
    )
}
