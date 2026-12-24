// SPDX-License-Identifier: GPL-3.0-only
//! Shared button primitive for chrome toolbars and modal dialogs.

use gpui::{
    AnyElement, Context, Div, ElementId, IntoElement, MouseButton, SharedString, Stateful, div,
    prelude::*, px, rgb,
};

use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

/// Semantic color variant shared by text and icon buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ButtonVariant {
    Default,
    Active,
    Danger,
}

/// Resolved palette tokens for one [`ButtonVariant`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ButtonColors {
    pub(crate) bg: u32,
    pub(crate) border: u32,
    pub(crate) text: u32,
    pub(crate) hover: u32,
}

impl ButtonVariant {
    /// Map a boolean active flag to [`ButtonVariant::Active`] or [`ButtonVariant::Default`].
    pub(crate) fn from_active(active: bool) -> Self {
        if active { Self::Active } else { Self::Default }
    }

    /// Resolve this variant's background, border, text and hover tokens from `palette`.
    pub(crate) fn colors(self, palette: &ThemePalette) -> ButtonColors {
        match self {
            Self::Default => ButtonColors {
                bg: palette.btn_bg,
                border: palette.btn_border,
                text: palette.btn_text,
                hover: palette.btn_hover,
            },
            Self::Active => ButtonColors {
                bg: palette.btn_active_bg,
                border: palette.btn_active_border,
                text: palette.btn_active_text,
                hover: palette.btn_active_hover,
            },
            Self::Danger => ButtonColors {
                bg: palette.danger_btn_bg,
                border: palette.danger_btn_bg,
                text: palette.btn_active_text,
                hover: palette.btn_active_hover,
            },
        }
    }
}

/// Spacing preset separating dense toolbar buttons from dialog actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ButtonLayout {
    /// Borderless compact button used in chrome bars.
    Toolbar,
    /// Bordered compact button used in option groups and title bars (`px_2`).
    Compact,
    /// Bordered dialog action button (`px_3`).
    Roomy,
}

fn button_base(
    id: impl Into<ElementId>,
    variant: ButtonVariant,
    layout: ButtonLayout,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> Stateful<Div> {
    let colors = variant.colors(palette);
    let button = div()
        .id(id)
        .rounded_sm()
        .bg(rgb(colors.bg))
        .text_color(rgb(colors.text))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(colors.hover)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }));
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

/// Render a label button that dispatches `action` when clicked.
pub(crate) fn text_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    layout: ButtonLayout,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    button_base(id, variant, layout, palette, action, cx)
        .text_xs()
        .child(label.into())
        .into_any_element()
}

/// Render an icon-only button wrapping `glyph` that dispatches `action` when clicked.
pub(crate) fn icon_button(
    id: impl Into<ElementId>,
    glyph: impl IntoElement,
    variant: ButtonVariant,
    layout: ButtonLayout,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    button_base(id, variant, layout, palette, action, cx)
        .flex()
        .items_center()
        .justify_center()
        .child(glyph)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{ButtonColors, ButtonVariant};
    use crate::theme::ThemePalette;

    #[test]
    fn button_variants_resolve_to_palette_tokens() {
        let dark = ThemePalette::dark();
        assert_eq!(
            ButtonVariant::Default.colors(&dark),
            ButtonColors {
                bg: dark.btn_bg,
                border: dark.btn_border,
                text: dark.btn_text,
                hover: dark.btn_hover,
            }
        );
        assert_eq!(
            ButtonVariant::Active.colors(&dark),
            ButtonColors {
                bg: dark.btn_active_bg,
                border: dark.btn_active_border,
                text: dark.btn_active_text,
                hover: dark.btn_active_hover,
            }
        );
        assert_eq!(
            ButtonVariant::Danger.colors(&dark),
            ButtonColors {
                bg: dark.danger_btn_bg,
                border: dark.danger_btn_bg,
                text: dark.btn_active_text,
                hover: dark.btn_active_hover,
            }
        );
    }

    #[test]
    fn from_active_maps_bool_to_active_or_default() {
        assert_eq!(ButtonVariant::from_active(true), ButtonVariant::Active);
        assert_eq!(ButtonVariant::from_active(false), ButtonVariant::Default);
    }

    #[test]
    fn button_palette_resolution_follows_light_and_dark_themes() {
        let light = ThemePalette::light();
        assert_ne!(
            ButtonVariant::Danger.colors(&light).bg,
            ButtonVariant::Default.colors(&light).bg
        );
        assert_ne!(
            ButtonVariant::Default.colors(&light),
            ButtonVariant::Default.colors(&ThemePalette::dark())
        );
    }
}
