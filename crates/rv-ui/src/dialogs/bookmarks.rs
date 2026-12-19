// SPDX-License-Identifier: GPL-3.0-only
//! Top-right `Bookmarks` utility panel (`+ Bookmark Current`, Jump, Remove).

use gpui::{AnyElement, Context, FontWeight, MouseButton, SharedString, div, prelude::*, px, rgb};
use rv_core::{BookmarkEntry, Command, ViewSnapshot};

use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

/// Resolve a concise display name for a [`BookmarkEntry`].
pub fn bookmark_display_name(entry: &BookmarkEntry) -> String {
    if let Some(label) = entry.label.as_deref().map(str::trim)
        && !label.is_empty()
    {
        return label.to_owned();
    }
    entry
        .path
        .file_name()
        .and_then(|name| name.to_str())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| entry.path.display().to_string())
}

/// Render the `Bookmarks` top-right panel (`Add`, `Jump`, `Remove`).
pub fn render_bookmarks_panel(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let close_hover = palette.btn_hover;
    let header = div()
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(tr.t("dialog-bookmarks-title")),
        )
        .child(
            div()
                .id("rv-bookmarks-close")
                .flex()
                .items_center()
                .justify_center()
                .px_2()
                .py_1()
                .rounded_sm()
                .bg(rgb(palette.btn_bg))
                .text_color(rgb(palette.btn_text))
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(close_hover)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, window, cx| {
                    this.handle_ui_action(UiAction::CloseTopPanel, window, cx);
                }))
                .child(icon(UiIcon::X, 12.0, palette.btn_text)),
        );

    let add_btn = div()
        .id("rv-bookmarks-add")
        .w_full()
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(rgb(palette.btn_active_bg))
        .text_color(rgb(palette.btn_active_text))
        .text_xs()
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|this, _, window, cx| {
            this.handle_ui_action(UiAction::Dispatch(Command::AddBookmark), window, cx);
        }))
        .child(tr.t("dialog-bookmarks-add"));

    let mut list = div()
        .flex()
        .flex_col()
        .gap_1()
        .max_h(px(280.0))
        .overflow_hidden();

    if snap.bookmarks.is_empty() {
        list = list.child(
            div()
                .py_2()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("dialog-bookmarks-empty")),
        );
    } else {
        for (idx, entry) in snap.bookmarks.iter().enumerate() {
            let label: SharedString =
                format!("{}. {}", idx + 1, bookmark_display_name(entry)).into();
            let jump_id: SharedString = format!("rv-bookmark-jump-{idx}").into();
            let remove_id: SharedString = format!("rv-bookmark-remove-{idx}").into();

            let row = div()
                .flex()
                .flex_row()
                .justify_between()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .id(jump_id)
                        .flex_1()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .bg(rgb(palette.row_alt_bg))
                        .text_color(rgb(palette.text_primary))
                        .text_xs()
                        .overflow_hidden()
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.handle_ui_action(
                                UiAction::Dispatch(Command::JumpBookmark(idx)),
                                window,
                                cx,
                            );
                        }))
                        .child(label),
                )
                .child(
                    div()
                        .id(remove_id)
                        .flex()
                        .items_center()
                        .justify_center()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .bg(rgb(palette.danger_btn_bg))
                        .text_color(rgb(palette.btn_active_text))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.handle_ui_action(
                                UiAction::Dispatch(Command::RemoveBookmark(idx)),
                                window,
                                cx,
                            );
                        }))
                        .child(icon(UiIcon::X, 12.0, palette.btn_active_text)),
                );

            list = list.child(row);
        }
    }

    div()
        .id("rv-bookmarks-panel")
        .occlude()
        .w(px(300.0))
        .bg(rgb(palette.surface_elevated_bg))
        .border_1()
        .border_color(rgb(palette.surface_border))
        .rounded_md()
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
        .text_color(rgb(palette.text_primary))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(header)
        .child(add_btn)
        .child(list)
        .into_any_element()
}
