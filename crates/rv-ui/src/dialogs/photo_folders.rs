// SPDX-License-Identifier: GPL-3.0-only
//! Top-right `Copy to Photo Folder` (slots 1..=20) panel.

use std::path::{Path, PathBuf};

use gpui::{AnyElement, Context, FontWeight, MouseButton, SharedString, div, prelude::*, px, rgb};
use rv_core::{Command, ViewSnapshot};

use crate::chrome::action_button;
use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

/// Maximum number of configured quick-copy photo folder slots (`1..=20`).
pub const MAX_PHOTO_FOLDER_SLOTS: usize = 20;

/// Map a zero-based folder index to its 1-based slot (`1..=20`), or `None` if out of range.
pub fn photo_folder_slot_number(index: usize) -> Option<u8> {
    if index < MAX_PHOTO_FOLDER_SLOTS {
        Some((index + 1) as u8)
    } else {
        None
    }
}

/// Collect up to [`MAX_PHOTO_FOLDER_SLOTS`] valid `(slot_1_based, path)` pairs.
pub fn valid_photo_folder_slots(folders: &[PathBuf]) -> Vec<(u8, &PathBuf)> {
    folders
        .iter()
        .take(MAX_PHOTO_FOLDER_SLOTS)
        .enumerate()
        .filter_map(|(idx, path)| photo_folder_slot_number(idx).map(|slot| (slot, path)))
        .collect()
}

/// Format a photo folder path into a concise folder name.
pub fn format_photo_folder_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| path.display().to_string())
}

/// Render the `Copy to Photo Folder` (slots 1..=20) top-right panel.
pub fn render_photo_folders_panel(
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
                .child(tr.t("dialog-photofolders-title")),
        )
        .child(
            div()
                .id("rv-photo-folders-close")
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

    let slots = valid_photo_folder_slots(&snap.config.photo_folders);
    let mut body = div()
        .flex()
        .flex_col()
        .gap_1()
        .max_h(px(320.0))
        .overflow_hidden();

    if slots.is_empty() {
        body = body.child(
            div()
                .py_2()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("dialog-photofolders-empty")),
        );
    } else {
        for (slot, path) in slots {
            let folder_name = format_photo_folder_name(path);
            let label: SharedString = format!("[{slot}] {folder_name}").into();
            let sub_path: SharedString = path.display().to_string().into();
            let row_id: SharedString = format!("rv-photo-folder-{slot}").into();

            let row = div()
                .id(row_id)
                .w_full()
                .px_2()
                .py_1()
                .rounded_sm()
                .bg(rgb(palette.row_alt_bg))
                .flex()
                .flex_col()
                .gap_1()
                .overflow_hidden()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.handle_ui_action(
                        UiAction::Dispatch(Command::CopyToPhotoFolder(slot)),
                        window,
                        cx,
                    );
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(palette.text_primary))
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(palette.text_muted))
                                        .child(sub_path),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(action_button(
                                    format!("rv-photo-folder-move-{slot}"),
                                    tr.t("dialog-photofolders-move"),
                                    false,
                                    palette,
                                    UiAction::Dispatch(Command::MoveToPhotoFolder(slot)),
                                    cx,
                                ))
                                .child(action_button(
                                    format!("rv-photo-folder-open-{slot}"),
                                    tr.t("dialog-photofolders-open"),
                                    false,
                                    palette,
                                    UiAction::OpenDirectory(path.clone()),
                                    cx,
                                )),
                        ),
                );

            body = body.child(row);
        }
    }

    div()
        .id("rv-photo-folders-panel")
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
        .child(body)
        .into_any_element()
}
