// SPDX-License-Identifier: GPL-3.0-only
//! Floating context menu at `(x, y)` clamped within the viewport.

use gpui::{AnyElement, Context, MouseButton, SharedString, div, prelude::*, px, rgb};
use rv_core::{Command, OverlayState, SortOrder, ViewSnapshot};

use super::ChromeFrameParams;
use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, TopPanelKind, UiAction, UiModalKind};

const MENU_WIDTH: f32 = 284.0;
const MENU_HEIGHT: f32 = 612.0;

/// Label for the context menu row toggling window chrome visibility.
pub fn chrome_toggle_label(hide_chrome: bool) -> &'static str {
    if hide_chrome {
        "Show Chrome"
    } else {
        "Hide Chrome"
    }
}

pub(super) fn chrome_toggle_label_localized(hide_chrome: bool, tr: &Translator) -> String {
    if hide_chrome {
        tr.t("ctx-show-chrome")
    } else {
        tr.t("ctx-hide-chrome")
    }
}

/// Clamp floating context menu `(x, y)` inside `(view_w, view_h)` with a small margin.
pub fn clamp_menu_position(
    x: f32,
    y: f32,
    menu_w: f32,
    menu_h: f32,
    view_w: f32,
    view_h: f32,
) -> (f32, f32) {
    let max_x = (view_w - menu_w - 4.0).max(4.0);
    let max_y = (view_h - menu_h - 4.0).max(4.0);
    (x.clamp(4.0, max_x), y.clamp(4.0, max_y))
}

pub(super) fn render_context_menu(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    params: ChromeFrameParams<'_>,
    cx: &mut Context<ViewerShell>,
) -> Option<AnyElement> {
    let OverlayState::ContextMenu { x, y } = snap.chrome.overlay else {
        return None;
    };
    let (left, top) =
        clamp_menu_position(x, y, MENU_WIDTH, MENU_HEIGHT, params.view_w, params.view_h);
    let tr = params.translator;
    let palette = params.palette;

    let quick_row = div()
        .flex()
        .items_center()
        .justify_between()
        .gap_1()
        .pb_1()
        .border_b_1()
        .border_color(rgb(palette.surface_border))
        .child(quick_icon(
            "rv-cm-q-img",
            UiIcon::Image,
            palette,
            UiAction::ToggleTopPanel(TopPanelKind::Image),
            cx,
        ))
        .child(quick_icon(
            "rv-cm-q-dir",
            UiIcon::Folder,
            palette,
            UiAction::RevealInExplorer,
            cx,
        ))
        .child(quick_icon(
            "rv-cm-q-copy",
            UiIcon::Copy,
            palette,
            UiAction::CopyImagePathToClipboard,
            cx,
        ))
        .child(quick_icon(
            "rv-cm-q-list",
            UiIcon::List,
            palette,
            UiAction::OpenModal(UiModalKind::FileNavigator),
            cx,
        ))
        .child(quick_icon(
            "rv-cm-q-edit",
            UiIcon::Pencil,
            palette,
            UiAction::OpenExternalEditor,
            cx,
        ))
        .child(quick_icon(
            "rv-cm-q-about",
            UiIcon::Info,
            palette,
            UiAction::OpenModal(UiModalKind::About),
            cx,
        ))
        .child(quick_icon(
            "rv-cm-q-close",
            UiIcon::X,
            palette,
            UiAction::Dispatch(Command::CloseOverlays),
            cx,
        ));

    let rotate_row = div()
        .px_2()
        .py(px(3.0))
        .flex()
        .items_center()
        .justify_between()
        .gap_1()
        .child(
            div()
                .text_color(rgb(palette.text_secondary))
                .child(tr.t("ctx-rotate")),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(mini_rot_btn(
                    "rv-cm-r0",
                    "0",
                    palette,
                    UiAction::Dispatch(Command::ResetTransform),
                    cx,
                ))
                .child(mini_rot_btn(
                    "rv-cm-rccw",
                    tr.t("ctx-rotate-ccw"),
                    palette,
                    UiAction::Dispatch(Command::RotateCcw),
                    cx,
                ))
                .child(mini_rot_btn(
                    "rv-cm-rcw",
                    tr.t("ctx-rotate-cw"),
                    palette,
                    UiAction::Dispatch(Command::RotateCw),
                    cx,
                ))
                .child(mini_rot_btn(
                    "rv-cm-r180",
                    "180",
                    palette,
                    UiAction::Rotate180,
                    cx,
                )),
        );

    let hdr_label = if ui.hdr_preview_checked {
        tr.t("ctx-hdr-checked")
    } else {
        tr.t("ctx-hdr")
    };

    Some(
        div()
            .id("rv-context-menu")
            .occlude()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(MENU_WIDTH))
            .p_2()
            .rounded_lg()
            .bg(rgb(palette.surface_bg))
            .border_1()
            .border_color(rgb(palette.surface_border))
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(1.0))
            .text_xs()
            .text_color(rgb(palette.text_primary))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .child(quick_row)
            .child(menu_row(
                "rv-cm-open",
                tr.t("menu-open"),
                "Ctrl+O",
                palette,
                UiAction::Dispatch(Command::RequestOpenFileDialog),
                cx,
            ))
            .child(menu_row(
                "rv-cm-sort",
                tr.t("ctx-sort-by-name"),
                "Alt+S",
                palette,
                UiAction::Dispatch(Command::SetSortOrder(SortOrder::NameAsc)),
                cx,
            ))
            .child(rotate_row)
            .child(menu_row(
                "rv-cm-image",
                tr.t("ctx-image"),
                "",
                palette,
                UiAction::ToggleTopPanel(TopPanelKind::Image),
                cx,
            ))
            .child(menu_row(
                "rv-cm-hdr",
                hdr_label,
                "",
                palette,
                UiAction::ToggleHdrPreview,
                cx,
            ))
            .child(menu_row(
                "rv-cm-zoom",
                tr.t("ctx-zoom"),
                "",
                palette,
                UiAction::ToggleTopPanel(TopPanelKind::Zoom),
                cx,
            ))
            .child(menu_row(
                "rv-cm-slide",
                tr.t("ctx-slideshow"),
                "",
                palette,
                UiAction::ToggleTopPanel(TopPanelKind::Slideshow),
                cx,
            ))
            .child(menu_row(
                "rv-cm-bmk",
                tr.t("ctx-bookmarks"),
                "",
                palette,
                UiAction::ToggleTopPanel(TopPanelKind::Bookmarks),
                cx,
            ))
            .child(menu_row(
                "rv-cm-exif",
                tr.t("ctx-exif"),
                "Tab",
                palette,
                UiAction::Dispatch(Command::ToggleExifOverlay),
                cx,
            ))
            .child(menu_row(
                "rv-cm-meta",
                tr.t("ctx-meta-info"),
                "",
                palette,
                UiAction::OpenModal(UiModalKind::MetaInformation),
                cx,
            ))
            .child(menu_row(
                "rv-cm-chrome",
                chrome_toggle_label_localized(snap.chrome.hide_chrome, tr),
                "",
                palette,
                UiAction::Dispatch(Command::ToggleHideChrome),
                cx,
            ))
            .child(menu_sep(palette))
            .child(menu_row(
                "rv-cm-copypath",
                tr.t("ctx-copy-path"),
                "Ctrl+C",
                palette,
                UiAction::CopyImagePathToClipboard,
                cx,
            ))
            .child(menu_row(
                "rv-cm-reveal",
                tr.t("ctx-reveal-explorer"),
                "Ctrl+Enter",
                palette,
                UiAction::RevealInExplorer,
                cx,
            ))
            .child(menu_row(
                "rv-cm-ext",
                tr.t("ctx-open-external"),
                "Ctrl+E",
                palette,
                UiAction::OpenExternalEditor,
                cx,
            ))
            .child(menu_row(
                "rv-cm-copyto",
                tr.t("ctx-copy-to-photo-folder"),
                "",
                palette,
                UiAction::ToggleTopPanel(TopPanelKind::CopyToFolder),
                cx,
            ))
            .child(menu_row(
                "rv-cm-delete",
                tr.t("ctx-delete"),
                "Del",
                palette,
                UiAction::Dispatch(Command::DeleteCurrent {
                    permanent_override: false,
                }),
                cx,
            ))
            .child(menu_sep(palette))
            .child(menu_row(
                "rv-cm-logs",
                tr.t("menu-open-logs"),
                "",
                palette,
                UiAction::Dispatch(Command::OpenLogsDir),
                cx,
            ))
            .child(menu_row(
                "rv-cm-updates",
                tr.t("menu-check-updates"),
                "",
                palette,
                UiAction::Dispatch(Command::CheckForUpdates { manual: true }),
                cx,
            ))
            .child(menu_row(
                "rv-cm-settings",
                tr.t("menu-settings"),
                "Ctrl+,",
                palette,
                UiAction::OpenModal(UiModalKind::Settings),
                cx,
            ))
            .child(menu_row(
                "rv-cm-about",
                tr.t("ctx-about"),
                "F1",
                palette,
                UiAction::OpenModal(UiModalKind::About),
                cx,
            ))
            .child(menu_row(
                "rv-cm-exit",
                tr.t("ctx-exit"),
                "X",
                palette,
                UiAction::Dispatch(Command::CloseApp),
                cx,
            ))
            .into_any_element(),
    )
}

fn menu_sep(palette: &ThemePalette) -> impl IntoElement {
    div()
        .my_1()
        .border_t_1()
        .border_color(rgb(palette.surface_border))
}

fn quick_icon(
    id: &'static str,
    glyph: UiIcon,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> impl IntoElement {
    let hover_bg = palette.btn_hover;
    div()
        .id(id)
        .w(px(30.0))
        .h(px(30.0))
        .rounded_sm()
        .bg(rgb(palette.btn_bg))
        .text_color(rgb(palette.btn_text))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(hover_bg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(UiAction::Dispatch(Command::CloseOverlays), window, cx);
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(icon(glyph, 16.0, palette.btn_text))
}

fn mini_rot_btn(
    id: &'static str,
    label: impl Into<SharedString>,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> impl IntoElement {
    let hover_bg = palette.btn_active_bg;
    let hover_fg = palette.btn_active_text;
    div()
        .id(id)
        .px_1()
        .py(px(2.0))
        .rounded_sm()
        .bg(rgb(palette.btn_bg))
        .text_color(rgb(palette.btn_text))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(hover_bg)).text_color(rgb(hover_fg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
            this.handle_ui_action(UiAction::Dispatch(Command::CloseOverlays), window, cx);
        }))
        .child(label.into())
}

fn menu_row(
    id: &'static str,
    label: impl Into<SharedString>,
    shortcut: &'static str,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> impl IntoElement {
    let hover_bg = palette.btn_active_bg;
    let hover_fg = palette.btn_active_text;
    div()
        .id(id)
        .px_2()
        .py(px(3.0))
        .min_h(px(22.0))
        .rounded_sm()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(hover_bg)).text_color(rgb(hover_fg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(UiAction::Dispatch(Command::CloseOverlays), window, cx);
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(label.into())
        .child(div().text_color(rgb(palette.text_muted)).child(shortcut))
}
