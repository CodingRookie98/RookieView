// SPDX-License-Identifier: GPL-3.0-only
//! Floating context menu at `(x, y)` clamped within the viewport.

use std::path::Path;

use gpui::{AnyElement, Context, MouseButton, SharedString, div, prelude::*, px, rgb};
use rv_core::{Command, OverlayState, SortOrder, ViewSnapshot};

use super::ChromeFrameParams;
use crate::archive_flow::is_archive_read_only;
use crate::chrome::archive_status::nested_archive_element_id;
use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, TopPanelKind, UiAction, UiModalKind};

const MENU_WIDTH: f32 = 284.0;
/// Approximate context menu height used to clamp placement inside the viewport.
pub const CONTEXT_MENU_HEIGHT: f32 = 724.0;

/// Descriptor for one of the seven quick-bar icons in the context menu.
#[derive(Debug, Clone, PartialEq)]
pub struct QuickBarItem {
    /// Stable element id for the quick icon.
    pub id: &'static str,
    /// Monochrome embedded icon glyph.
    pub glyph: UiIcon,
    /// Click action, or `None` when a disk-only action is disabled for in-memory images.
    pub action: Option<UiAction>,
    /// Whether this action requires a backing file on disk.
    pub disk_only: bool,
}

/// Build the 7-icon quick bar for the current document path.
///
/// The copy icon always copies the image pixels; disk-only actions (rename, external editor,
/// reveal) are disabled cleanly when viewing an in-memory clipboard image.
pub fn quick_bar_items(current_path: Option<&Path>) -> Vec<QuickBarItem> {
    let has_disk_path = current_path.is_some();
    let item = |id: &'static str, glyph: UiIcon, action: UiAction, disk_only: bool| QuickBarItem {
        id,
        glyph,
        action: (has_disk_path || !disk_only).then_some(action),
        disk_only,
    };
    vec![
        item(
            "rv-cm-q-img",
            UiIcon::Image,
            UiAction::ToggleTopPanel(TopPanelKind::Image),
            false,
        ),
        item(
            "rv-cm-q-copy",
            UiIcon::Copy,
            UiAction::CopyImageToClipboard,
            false,
        ),
        item(
            "rv-cm-q-save",
            UiIcon::Save,
            UiAction::SaveVisibleImage,
            false,
        ),
        item(
            "rv-cm-q-rename",
            UiIcon::Pencil,
            UiAction::OpenModal(UiModalKind::Rename),
            true,
        ),
        item(
            "rv-cm-q-edit",
            UiIcon::ExternalLink,
            UiAction::OpenExternalEditor,
            true,
        ),
        item(
            "rv-cm-q-dir",
            UiIcon::Folder,
            UiAction::RevealInExplorer,
            true,
        ),
        item(
            "rv-cm-q-close",
            UiIcon::X,
            UiAction::Dispatch(Command::CloseOverlays),
            false,
        ),
    ]
}

/// Build the quick bar for a snapshot, disabling disk-only actions in archive sessions.
pub fn quick_bar_items_for_snapshot(snap: &ViewSnapshot<'_>) -> Vec<QuickBarItem> {
    let mut items = quick_bar_items(snap.document.current_path);
    if is_archive_read_only(snap) {
        for item in &mut items {
            if item.disk_only {
                item.action = None;
            }
        }
    }
    items
}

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
    let (left, top) = clamp_menu_position(
        x,
        y,
        MENU_WIDTH,
        CONTEXT_MENU_HEIGHT,
        params.view_w,
        params.view_h,
    );
    let tr = params.translator;
    let palette = params.palette;
    let archive_read_only = is_archive_read_only(snap);
    let has_current_path = snap.document.current_path.is_some() && !archive_read_only;

    let mut quick_row = div()
        .flex()
        .items_center()
        .justify_between()
        .gap_1()
        .pb_1()
        .border_b_1()
        .border_color(rgb(palette.surface_border));
    for item in quick_bar_items_for_snapshot(snap) {
        quick_row = quick_row.child(quick_icon(item.id, item.glyph, palette, item.action, cx));
    }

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

    let hdr_active = super::menubar::panel_hdr::hdr_button_is_active(
        &ui.hdr_display_caps,
        snap.config.hdr_output_mode,
    );
    let hdr_label = if hdr_active {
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
                "rv-cm-copyimage",
                tr.t("ctx-copy-image"),
                "Ctrl+C",
                palette,
                UiAction::CopyImageToClipboard,
                cx,
            ))
            .child(menu_row(
                "rv-cm-savevisible",
                tr.t("ctx-save-visible"),
                "Ctrl+Alt+S",
                palette,
                UiAction::SaveVisibleImage,
                cx,
            ))
            .child(menu_row(
                "rv-cm-paste",
                tr.t("ctx-paste"),
                "Ctrl+V",
                palette,
                UiAction::PasteFromClipboard,
                cx,
            ))
            .child(menu_row_optional(
                "rv-cm-rename",
                tr.t("ctx-rename"),
                "F2",
                palette,
                has_current_path.then_some(UiAction::OpenModal(UiModalKind::Rename)),
                cx,
            ))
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
                "Alt+H",
                palette,
                UiAction::ToggleTopPanel(TopPanelKind::Hdr),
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
            .child(menu_row_optional(
                "rv-cm-copypath",
                tr.t("ctx-copy-path"),
                "Ctrl+Shift+C",
                palette,
                has_current_path.then_some(UiAction::CopyImagePathToClipboard),
                cx,
            ))
            .child(menu_row_optional(
                "rv-cm-reveal",
                tr.t("ctx-reveal-explorer"),
                "Ctrl+Enter",
                palette,
                has_current_path.then_some(UiAction::RevealInExplorer),
                cx,
            ))
            .child(menu_row_optional(
                "rv-cm-ext",
                tr.t("ctx-open-external"),
                "Ctrl+E",
                palette,
                has_current_path.then_some(UiAction::OpenExternalEditor),
                cx,
            ))
            .child(menu_row_optional(
                "rv-cm-copyto",
                tr.t("ctx-copy-to-photo-folder"),
                "",
                palette,
                has_current_path.then_some(UiAction::ToggleTopPanel(TopPanelKind::CopyToFolder)),
                cx,
            ))
            .child(menu_row_optional(
                "rv-cm-delete",
                tr.t("ctx-delete"),
                "Del",
                palette,
                has_current_path.then_some(UiAction::Dispatch(Command::DeleteCurrent {
                    permanent_override: false,
                })),
                cx,
            ))
            .children(archive_menu_rows(ui, tr, palette, cx))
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

/// Context-menu rows for nested archive navigation: "Go Up" when inside a nested archive, then
/// one row per nested archive entry of the current layer (stable per-entry element ids).
fn archive_menu_rows(
    ui: &ShellUiState,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> Vec<AnyElement> {
    let mut rows: Vec<AnyElement> = Vec::new();
    if let Some(action) = crate::chrome::archive_status::archive_context_parent_action(ui) {
        rows.push(
            menu_row(
                "rv-cm-ar-up",
                tr.t("archive-error-parent"),
                "",
                palette,
                action,
                cx,
            )
            .into_any_element(),
        );
    }
    for (entry_id, action) in crate::chrome::archive_status::nested_archive_actions(ui) {
        let label = ui
            .archive
            .nested_archives
            .iter()
            .find(|entry| entry.id == entry_id)
            .map(|entry| entry.display_name.clone())
            .unwrap_or_default();
        rows.push(
            menu_row(
                nested_archive_element_id(entry_id),
                label,
                "",
                palette,
                action,
                cx,
            )
            .into_any_element(),
        );
    }
    rows
}

fn quick_icon(
    id: &'static str,
    glyph: UiIcon,
    palette: &ThemePalette,
    action: Option<UiAction>,
    cx: &mut Context<ViewerShell>,
) -> impl IntoElement {
    let mut button = div()
        .id(id)
        .w(px(30.0))
        .h(px(30.0))
        .rounded_sm()
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    if let Some(action) = action {
        let hover_bg = palette.btn_hover;
        button = button
            .bg(rgb(palette.btn_bg))
            .text_color(rgb(palette.btn_text))
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(hover_bg)))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.handle_ui_action(UiAction::Dispatch(Command::CloseOverlays), window, cx);
                this.handle_ui_action(action.clone(), window, cx);
            }))
            .child(icon(glyph, 16.0, palette.btn_text));
    } else {
        button = button
            .bg(rgb(palette.surface_bg))
            .text_color(rgb(palette.text_muted))
            .child(icon(glyph, 16.0, palette.text_muted));
    }
    button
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
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    shortcut: &'static str,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> impl IntoElement {
    menu_row_optional(id, label, shortcut, palette, Some(action), cx)
}

fn menu_row_optional(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    shortcut: &'static str,
    palette: &ThemePalette,
    action: Option<UiAction>,
    cx: &mut Context<ViewerShell>,
) -> impl IntoElement {
    let label = label.into();
    let id: gpui::ElementId = id.into();
    let Some(action) = action else {
        return div()
            .id(id)
            .px_2()
            .py(px(3.0))
            .min_h(px(22.0))
            .rounded_sm()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .text_color(rgb(palette.text_muted))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(label)
            .child(div().text_color(rgb(palette.text_muted)).child(shortcut));
    };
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
        .child(label)
        .child(div().text_color(rgb(palette.text_muted)).child(shortcut))
}
