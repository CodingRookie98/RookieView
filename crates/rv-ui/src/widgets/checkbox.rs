// SPDX-License-Identifier: GPL-3.0-only
//! Shared checkbox row primitive for settings and confirmation dialogs.

use gpui::{AnyElement, Context, ElementId, MouseButton, SharedString, div, prelude::*, px, rgb};

use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CheckboxColors {
    border: u32,
    mark: u32,
    fill: u32,
}

fn checkbox_colors(checked: bool, enabled: bool, palette: &ThemePalette) -> CheckboxColors {
    if !enabled {
        CheckboxColors {
            border: palette.text_muted,
            mark: palette.text_muted,
            fill: palette.surface_bg,
        }
    } else if checked {
        CheckboxColors {
            border: palette.btn_active_border,
            mark: palette.accent_text,
            fill: palette.surface_bg,
        }
    } else {
        CheckboxColors {
            border: palette.btn_border,
            mark: palette.accent_text,
            fill: palette.surface_bg,
        }
    }
}

fn indicator(checked: bool, enabled: bool, palette: &ThemePalette) -> AnyElement {
    let colors = checkbox_colors(checked, enabled, palette);
    let mut indicator = div()
        .w(px(14.0))
        .h(px(14.0))
        .flex_shrink_0()
        .rounded_sm()
        .border_1()
        .border_color(rgb(colors.border))
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(colors.fill));
    if checked {
        indicator = indicator.child(
            div()
                .w(px(8.0))
                .h(px(8.0))
                .rounded_sm()
                .bg(rgb(colors.mark)),
        );
    }
    indicator.into_any_element()
}

fn label_text(label: impl Into<SharedString>, enabled: bool, palette: &ThemePalette) -> AnyElement {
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

/// Render an interactive checkbox row that dispatches `action` when clicked.
pub(crate) fn checkbox_row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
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
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(indicator(checked, true, palette))
        .child(label_text(label, true, palette))
        .into_any_element()
}

/// Render a non-interactive checked row while the underlying toggle is disabled.
pub(crate) fn disabled_checked_row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    palette: &ThemePalette,
) -> AnyElement {
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_1()
        .py_1()
        .rounded_sm()
        .child(indicator(true, false, palette))
        .child(label_text(label, false, palette))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{CheckboxColors, checkbox_colors};
    use crate::theme::ThemePalette;

    #[test]
    fn checkbox_colors_track_checked_and_disabled_states() {
        let palette = ThemePalette::dark();
        assert_eq!(
            checkbox_colors(false, true, &palette),
            CheckboxColors {
                border: palette.btn_border,
                mark: palette.accent_text,
                fill: palette.surface_bg,
            }
        );
        assert_eq!(
            checkbox_colors(true, true, &palette),
            CheckboxColors {
                border: palette.btn_active_border,
                mark: palette.accent_text,
                fill: palette.surface_bg,
            }
        );
        assert_eq!(
            checkbox_colors(true, false, &palette),
            CheckboxColors {
                border: palette.text_muted,
                mark: palette.text_muted,
                fill: palette.surface_bg,
            }
        );
    }
}
