// SPDX-License-Identifier: GPL-3.0-only
//! `Photo Folders` Settings section: configured quick-copy slots.

use fluent_bundle::FluentValue;
use gpui::{AnyElement, MouseButton, SharedString, div, prelude::*, px, rgb};
use rv_core::{Command, MAX_PHOTO_FOLDERS, ViewSnapshot};

use super::super::modal_controls::{
    ButtonLayout, ButtonVariant, DialogActionHost, DialogActions, text_button,
};
use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

pub(super) fn render_photo_folders_section<C: DialogActionHost>(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    actions: &DialogActions<C>,
) -> AnyElement {
    let count = snap.config.photo_folders.len();
    let at_limit = count >= MAX_PHOTO_FOLDERS;
    let count_label = tr.t_args(
        "settings-photo-folders-count",
        &[
            ("count", FluentValue::from(count.to_string())),
            ("max", FluentValue::from(MAX_PHOTO_FOLDERS.to_string())),
        ],
    );
    let mut body = div().flex().flex_col().gap_2().child(
        div()
            .flex()
            .flex_row()
            .justify_between()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_secondary))
                    .child(count_label),
            )
            .child(if at_limit {
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(tr.t("settings-photo-folders-limit"))
                    .into_any_element()
            } else {
                text_button(
                    "rv-settings-photo-add",
                    tr.t("settings-photo-folders-add"),
                    ButtonVariant::Active,
                    ButtonLayout::Compact,
                    palette,
                    UiAction::PickPhotoFolder,
                    actions,
                )
            }),
    );
    if snap.config.photo_folders.is_empty() {
        body = body.child(
            div()
                .py_2()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("settings-photo-folders-empty")),
        );
        return body.into_any_element();
    }
    let mut list = div().flex().flex_col().gap(px(2.0));
    for (index, path) in snap.config.photo_folders.iter().enumerate() {
        let row_id = SharedString::from(format!("rv-settings-photo-{index}"));
        let remove_id = SharedString::from(format!("rv-settings-photo-remove-{index}"));
        let display: SharedString = path.display().to_string().into();
        let action = UiAction::Dispatch(Command::RemovePhotoFolder(index));
        list = list.child(
            div()
                .id(row_id)
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .py(px(2.0))
                .rounded_sm()
                .bg(rgb(palette.row_alt_bg))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(rgb(palette.text_primary))
                        .child(display),
                )
                .child(
                    div()
                        .id(remove_id)
                        .flex()
                        .items_center()
                        .justify_center()
                        .px_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(rgb(palette.btn_bg))
                        .hover({
                            let hover = palette.btn_hover;
                            move |style| style.bg(rgb(hover))
                        })
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click({
                            let actions = actions.clone();
                            move |_, window, cx| actions.dispatch(action.clone(), window, cx)
                        })
                        .child(icon(UiIcon::X, 11.0, palette.btn_text)),
                ),
        );
    }
    body.child(list).into_any_element()
}
