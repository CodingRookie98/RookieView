// SPDX-License-Identifier: GPL-3.0-only
//! Dialog-local action routing and context-generic controls.
//!
//! Child modal entities (`FileNavigatorView`, `SettingsModalView`, `MetaInfoModalView`,
//! `UpdateModalView`) render with their own [`Context`] so local interactions call `cx.notify()`
//! on the child only. Controls in this module route [`UiAction`]s through a weak entity handle
//! ([`DialogActions`]) instead of borrowing a parent context, letting child renderers read the
//! session snapshot immutably while dispatching actions to themselves or [`ViewerShell`].

use gpui::{
    AnyElement, App, Context, Div, ElementId, IntoElement, MouseButton, SharedString, Stateful,
    WeakEntity, Window, div, prelude::*, px, rgb, rgba,
};

use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

pub(crate) use crate::widgets::button::{ButtonLayout, ButtonVariant};

/// Receiver of semantic [`UiAction`]s emitted by generic dialog controls.
pub trait DialogActionHost: 'static + Sized {
    /// Handle an action from a dialog control, notifying the appropriate entity.
    fn handle_dialog_action(
        &mut self,
        action: UiAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
}

impl DialogActionHost for ViewerShell {
    fn handle_dialog_action(
        &mut self,
        action: UiAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_ui_action(action, window, cx);
    }
}

/// Forward a child-modal action to the parent shell after the child entity update lease
/// is released. Dispatching synchronously from `DialogActionHost::handle_dialog_action`
/// would let parent modal teardown re-enter the still-leased child in `EntityMap`.
pub(crate) fn forward_action_to_parent(
    parent: WeakEntity<ViewerShell>,
    action: UiAction,
    window: &Window,
    cx: &mut App,
) {
    window.defer(cx, move |window, cx| {
        if let Some(parent) = parent.upgrade() {
            parent.update(cx, |shell, parent_cx| {
                shell.handle_ui_action(action, window, parent_cx);
            });
        }
    });
}

/// Cheap cloneable action router captured by dialog control click handlers.
pub(crate) struct DialogActions<C: DialogActionHost> {
    target: WeakEntity<C>,
}

impl<C: DialogActionHost> Clone for DialogActions<C> {
    fn clone(&self) -> Self {
        Self {
            target: self.target.clone(),
        }
    }
}

impl<C: DialogActionHost> DialogActions<C> {
    pub(crate) fn new(target: WeakEntity<C>) -> Self {
        Self { target }
    }

    pub(crate) fn from_context(cx: &Context<C>) -> Self {
        Self::new(cx.weak_entity())
    }

    pub(crate) fn dispatch(&self, action: UiAction, window: &mut Window, cx: &mut App) {
        let _ = self.target.update(cx, |this, cx| {
            this.handle_dialog_action(action, window, cx);
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DialogButtonColors {
    bg: u32,
    border: u32,
    text: u32,
    hover: u32,
}

fn dialog_button_colors(variant: ButtonVariant, palette: &ThemePalette) -> DialogButtonColors {
    match variant {
        ButtonVariant::Default => DialogButtonColors {
            bg: palette.btn_bg,
            border: palette.btn_border,
            text: palette.btn_text,
            hover: palette.btn_hover,
        },
        ButtonVariant::Active => DialogButtonColors {
            bg: palette.btn_active_bg,
            border: palette.btn_active_border,
            text: palette.btn_active_text,
            hover: palette.btn_active_hover,
        },
        ButtonVariant::Danger => DialogButtonColors {
            bg: palette.danger_btn_bg,
            border: palette.danger_btn_bg,
            text: palette.btn_active_text,
            hover: palette.btn_active_hover,
        },
    }
}

fn button_click_handler<C: DialogActionHost>(
    actions: &DialogActions<C>,
    action: UiAction,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
    let actions = actions.clone();
    move |_, window, cx| actions.dispatch(action.clone(), window, cx)
}

fn button_base<C: DialogActionHost>(
    id: impl Into<ElementId>,
    variant: ButtonVariant,
    layout: ButtonLayout,
    palette: &ThemePalette,
    action: UiAction,
    actions: &DialogActions<C>,
) -> Stateful<Div> {
    let colors = dialog_button_colors(variant, palette);
    let button = div()
        .id(id)
        .rounded_sm()
        .bg(rgb(colors.bg))
        .text_color(rgb(colors.text))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(colors.hover)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_click(button_click_handler(actions, action));
    match layout {
        ButtonLayout::Toolbar => button.px_2().py(px(3.0)),
        ButtonLayout::Compact => button
            .px_2()
            .py_1()
            .border_1()
            .border_color(rgb(colors.border)),
        ButtonLayout::Roomy => button
            .px_3()
            .py_1()
            .border_1()
            .border_color(rgb(colors.border)),
    }
}

/// Render a label button that routes `action` through `actions` when clicked.
pub(crate) fn text_button<C: DialogActionHost>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    layout: ButtonLayout,
    palette: &ThemePalette,
    action: UiAction,
    actions: &DialogActions<C>,
) -> AnyElement {
    button_base(id, variant, layout, palette, action, actions)
        .text_xs()
        .child(label.into())
        .into_any_element()
}

/// Render an icon-only button that routes `action` through `actions` when clicked.
pub(crate) fn icon_button<C: DialogActionHost>(
    id: impl Into<ElementId>,
    glyph: impl IntoElement,
    variant: ButtonVariant,
    layout: ButtonLayout,
    palette: &ThemePalette,
    action: UiAction,
    actions: &DialogActions<C>,
) -> AnyElement {
    button_base(id, variant, layout, palette, action, actions)
        .flex()
        .items_center()
        .justify_center()
        .child(glyph)
        .into_any_element()
}

fn checkbox_indicator(checked: bool, enabled: bool, palette: &ThemePalette) -> AnyElement {
    let (border, mark, fill) = if !enabled {
        (palette.text_muted, palette.text_muted, palette.surface_bg)
    } else if checked {
        (
            palette.btn_active_border,
            palette.accent_text,
            palette.surface_bg,
        )
    } else {
        (palette.btn_border, palette.accent_text, palette.surface_bg)
    };
    let mut indicator = div()
        .w(px(14.0))
        .h(px(14.0))
        .flex_shrink_0()
        .rounded_sm()
        .border_1()
        .border_color(rgb(border))
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(fill));
    if checked {
        indicator = indicator.child(div().w(px(8.0)).h(px(8.0)).rounded_sm().bg(rgb(mark)));
    }
    indicator.into_any_element()
}

fn checkbox_label(
    label: impl Into<SharedString>,
    enabled: bool,
    palette: &ThemePalette,
) -> AnyElement {
    let color = if enabled {
        palette.text_primary
    } else {
        palette.text_muted
    };
    div()
        .flex_1()
        .min_w_0()
        .text_xs()
        .text_color(rgb(color))
        .child(label.into())
        .into_any_element()
}

/// Render an interactive checkbox row that routes `action` through `actions` when clicked.
pub(crate) fn checkbox_row<C: DialogActionHost>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    palette: &ThemePalette,
    action: UiAction,
    actions: &DialogActions<C>,
) -> AnyElement {
    let hover_bg = palette.row_alt_bg;
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_1()
        .py_1()
        .rounded_sm()
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover_bg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(button_click_handler(actions, action))
        .child(checkbox_indicator(checked, true, palette))
        .child(checkbox_label(label, true, palette))
        .into_any_element()
}

pub(crate) use crate::widgets::checkbox::disabled_checked_row;

/// Render a dimmed full-window backdrop; clicking outside the card closes the active modal.
pub(crate) fn backdrop<C: DialogActionHost>(
    id: &'static str,
    palette: &ThemePalette,
    actions: &DialogActions<C>,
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
        .on_click(button_click_handler(actions, UiAction::CloseModal))
        .child(child)
        .into_any_element()
}

/// Render the elevated modal card shell; callers add sizing, content, and footer children.
pub(crate) fn card(id: &'static str, width: f32, palette: &ThemePalette) -> Stateful<Div> {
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
        .on_click(|_, _, cx| cx.stop_propagation())
}

/// Build the shared compact icon button used to dismiss a modal.
pub(crate) fn close_button<C: DialogActionHost>(
    id: &'static str,
    glyph: impl IntoElement,
    palette: &ThemePalette,
    action: UiAction,
    actions: &DialogActions<C>,
) -> AnyElement {
    icon_button(
        id,
        glyph,
        ButtonVariant::Default,
        ButtonLayout::Compact,
        palette,
        action,
        actions,
    )
}

/// Logical viewport dimensions with the shell fallbacks for zero/unknown windows.
pub(crate) fn viewport_dims(window: &Window) -> (f32, f32) {
    let viewport = window.viewport_size();
    let width = viewport.width.as_f32();
    let height = viewport.height.as_f32();
    (
        if width.is_finite() && width > 0.0 {
            width
        } else {
            1200.0
        },
        if height.is_finite() && height > 0.0 {
            height
        } else {
            800.0
        },
    )
}
