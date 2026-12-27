// SPDX-License-Identifier: GPL-3.0-only
//! Top responsive menubar (no wrapping, whole-item hiding by viewport width) and top-right
//! settings/utility panels (`Bookmarks`, `Group`, `Zoom`, `Image`, `Slideshow`, `Copy to`).

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, MouseButton, div, prelude::*, px, rgb};
use rv_core::{Command, OverlayState, SlideshowTransition, SortOrder, ViewSnapshot};

use super::panel_image;
use super::panel_zoom;
use super::titlebar::TITLEBAR_HEIGHT;
use super::{ChromeFrameParams, action_button, icon_action_button};
use crate::i18n::Translator;
use crate::icons::UiIcon;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, TopPanelKind, UiAction};
use crate::widgets::checkbox::checkbox_row;

pub(super) const MENUBAR_HEIGHT: f32 = 28.0;

/// Visibility flags for the right-hand menubar items after responsive width pruning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuVisibility {
    pub bookmarks: bool,
    pub group: bool,
    pub zoom: bool,
    pub hdr: bool,
    pub image: bool,
    pub slideshow: bool,
    pub copy_to: bool,
    pub pin: bool,
}

/// Compute which right-group menubar items remain visible at `view_w` without wrapping.
pub fn visible_menu_items(view_w: f32) -> MenuVisibility {
    if view_w >= 900.0 {
        MenuVisibility {
            bookmarks: true,
            group: true,
            zoom: true,
            hdr: true,
            image: true,
            slideshow: true,
            copy_to: true,
            pin: true,
        }
    } else if view_w >= 720.0 {
        MenuVisibility {
            bookmarks: false,
            group: true,
            zoom: true,
            hdr: true,
            image: true,
            slideshow: true,
            copy_to: true,
            pin: true,
        }
    } else if view_w >= 560.0 {
        MenuVisibility {
            bookmarks: false,
            group: false,
            zoom: false,
            hdr: true,
            image: true,
            slideshow: true,
            copy_to: true,
            pin: true,
        }
    } else if view_w >= 400.0 {
        MenuVisibility {
            bookmarks: false,
            group: false,
            zoom: false,
            hdr: false,
            image: false,
            slideshow: true,
            copy_to: true,
            pin: true,
        }
    } else {
        MenuVisibility {
            bookmarks: false,
            group: false,
            zoom: true,
            hdr: false,
            image: false,
            slideshow: false,
            copy_to: false,
            pin: true,
        }
    }
}

pub(super) fn render_menubar(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    params: ChromeFrameParams<'_>,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let vis = visible_menu_items(params.view_w);
    let tr = params.translator;
    let palette = params.palette;
    let file_action = if matches!(snap.chrome.overlay, OverlayState::ContextMenu { .. }) {
        UiAction::Dispatch(Command::CloseOverlays)
    } else {
        UiAction::Dispatch(Command::OpenContextMenu {
            x: 8.0,
            y: TITLEBAR_HEIGHT + MENUBAR_HEIGHT + 2.0,
        })
    };
    let gps_action = match snap.document.metadata.and_then(|meta| meta.gps_lat_lon) {
        Some((lat, lon)) => UiAction::OpenMap { lat, lon },
        None => UiAction::ShowToast(tr.t("gps-unavailable-toast")),
    };

    let mut right = div().flex_shrink_0().flex().items_center().gap_1();
    if vis.bookmarks {
        right = right.child(action_button(
            "rv-menu-bookmarks",
            tr.t("menu-bookmarks"),
            ui.active_top_panel == Some(TopPanelKind::Bookmarks),
            palette,
            UiAction::ToggleTopPanel(TopPanelKind::Bookmarks),
            cx,
        ));
    }
    if vis.group {
        right = right.child(action_button(
            "rv-menu-group",
            tr.t("menu-group"),
            ui.active_top_panel == Some(TopPanelKind::GroupSort),
            palette,
            UiAction::ToggleTopPanel(TopPanelKind::GroupSort),
            cx,
        ));
    }
    if vis.zoom {
        let mut zoom_button = div().relative().flex().items_center().child(action_button(
            "rv-menu-zoom",
            tr.t("menu-zoom"),
            ui.active_top_panel == Some(TopPanelKind::Zoom),
            palette,
            UiAction::ToggleTopPanel(TopPanelKind::Zoom),
            cx,
        ));
        if panel_zoom::zoom_lock_indicator_visible(snap.effects.zoom_lock) {
            zoom_button = zoom_button.child(
                div()
                    .id("rv-menu-zoom-active-dot")
                    .absolute()
                    .top(px(3.0))
                    .right(px(3.0))
                    .size(px(6.0))
                    .rounded_full()
                    .bg(rgb(palette.progress_fill_bg)),
            );
        }
        right = right.child(zoom_button);
    }
    if vis.hdr {
        let hdr_label = if ui.hdr_preview_checked {
            tr.t("menu-hdr-checked")
        } else {
            tr.t("menu-hdr-unchecked")
        };
        right = right.child(action_button(
            "rv-menu-hdr",
            hdr_label,
            ui.hdr_preview_checked,
            palette,
            UiAction::ToggleHdrPreview,
            cx,
        ));
    }
    if vis.image {
        let mut image_button = div().relative().flex().items_center().child(action_button(
            "rv-menu-image",
            tr.t("menu-image"),
            ui.active_top_panel == Some(TopPanelKind::Image),
            palette,
            UiAction::ToggleTopPanel(TopPanelKind::Image),
            cx,
        ));
        if panel_image::image_adjustments_indicator_visible(snap.effects.adjustments) {
            image_button = image_button.child(
                div()
                    .id("rv-menu-image-active-dot")
                    .absolute()
                    .top(px(3.0))
                    .right(px(3.0))
                    .size(px(6.0))
                    .rounded_full()
                    .bg(rgb(palette.progress_fill_bg)),
            );
        }
        right = right.child(image_button);
    }
    if vis.slideshow {
        right = right.child(action_button(
            "rv-menu-slideshow",
            tr.t("menu-slideshow"),
            ui.active_top_panel == Some(TopPanelKind::Slideshow) || snap.playback.slideshow.active,
            palette,
            UiAction::ToggleTopPanel(TopPanelKind::Slideshow),
            cx,
        ));
    }
    if vis.copy_to {
        right = right.child(action_button(
            "rv-menu-copy-to",
            tr.t("menu-copy-to"),
            ui.active_top_panel == Some(TopPanelKind::CopyToFolder),
            palette,
            UiAction::ToggleTopPanel(TopPanelKind::CopyToFolder),
            cx,
        ));
    }
    if vis.pin {
        right = right.child(action_button(
            "rv-menu-pin",
            tr.t("menu-pin"),
            snap.chrome.always_on_top,
            palette,
            UiAction::Dispatch(Command::ToggleAlwaysOnTop),
            cx,
        ));
    }

    div()
        .id("rv-menubar")
        .occlude()
        .absolute()
        .top(px(TITLEBAR_HEIGHT))
        .left(px(0.0))
        .w(px(params.view_w))
        .h(px(MENUBAR_HEIGHT))
        .px_2()
        .bg(rgb(palette.menubar_bg))
        .border_b_1()
        .border_color(rgb(palette.menubar_border))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap_1()
                .child(action_button(
                    "rv-menu-file",
                    tr.t("menu-file"),
                    matches!(snap.chrome.overlay, OverlayState::ContextMenu { .. }),
                    palette,
                    file_action,
                    cx,
                ))
                .child(action_button(
                    "rv-menu-exif",
                    tr.t("menu-exif"),
                    snap.chrome.exif_visible,
                    palette,
                    UiAction::Dispatch(Command::ToggleExifOverlay),
                    cx,
                ))
                .child(action_button(
                    "rv-menu-gps",
                    tr.t("menu-gps"),
                    false,
                    palette,
                    gps_action,
                    cx,
                )),
        )
        .child(right)
        .into_any_element()
}

pub(super) fn render_active_top_panel(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> Option<AnyElement> {
    let panel = ui.active_top_panel?;
    let top_offset = if snap.chrome.mini_title {
        TITLEBAR_HEIGHT + 4.0
    } else {
        TITLEBAR_HEIGHT + MENUBAR_HEIGHT + 4.0
    };

    let (title, body) = match panel {
        TopPanelKind::Bookmarks => (
            tr.t("panel-title-bookmarks"),
            crate::dialogs::render_bookmarks_panel(snap, tr, palette, cx),
        ),
        TopPanelKind::CopyToFolder => (
            tr.t("panel-title-copy-to"),
            crate::dialogs::render_photo_folders_panel(snap, tr, palette, cx),
        ),
        TopPanelKind::Image => (
            tr.t("panel-title-image"),
            panel_image::render_image_panel(snap, tr, palette, cx),
        ),
        TopPanelKind::Zoom => (
            tr.t("panel-title-zoom"),
            panel_zoom::render_zoom_panel(snap, tr, palette, cx),
        ),
        TopPanelKind::GroupSort => (
            tr.t("panel-title-sort"),
            render_sort_panel(snap, tr, palette, cx),
        ),
        TopPanelKind::Slideshow => (
            tr.t("panel-title-slideshow"),
            render_slideshow_panel(snap, tr, palette, cx),
        ),
    };

    Some(
        div()
            .id("rv-top-panel")
            .occlude()
            .absolute()
            .top(px(top_offset))
            .right(px(12.0))
            .w(px(300.0))
            .p_3()
            .rounded_lg()
            .bg(rgb(palette.surface_bg))
            .border_1()
            .border_color(rgb(palette.surface_border))
            .shadow_lg()
            .flex()
            .flex_col()
            .gap_2()
            .text_xs()
            .text_color(rgb(palette.text_primary))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(rgb(palette.surface_divider))
                    .pb_1()
                    .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(title))
                    .child(icon_action_button(
                        "rv-panel-close",
                        UiIcon::X,
                        12.0,
                        false,
                        palette,
                        UiAction::CloseTopPanel,
                        cx,
                    )),
            )
            .child(body)
            .into_any_element(),
    )
}

fn render_sort_panel(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    const OPTIONS: &[(&str, &str, SortOrder)] = &[
        ("rv-sort-na", "panel-sort-name-asc", SortOrder::NameAsc),
        ("rv-sort-nd", "panel-sort-name-desc", SortOrder::NameDesc),
        (
            "rv-sort-ma",
            "panel-sort-modified-asc",
            SortOrder::ModifiedAsc,
        ),
        (
            "rv-sort-md",
            "panel-sort-modified-desc",
            SortOrder::ModifiedDesc,
        ),
        ("rv-sort-tka", "panel-sort-taken-asc", SortOrder::TakenAsc),
        ("rv-sort-tkd", "panel-sort-taken-desc", SortOrder::TakenDesc),
        (
            "rv-sort-cra",
            "panel-sort-created-asc",
            SortOrder::CreatedAsc,
        ),
        (
            "rv-sort-crd",
            "panel-sort-created-desc",
            SortOrder::CreatedDesc,
        ),
        ("rv-sort-sa", "panel-sort-size-asc", SortOrder::SizeAsc),
        ("rv-sort-sd", "panel-sort-size-desc", SortOrder::SizeDesc),
        ("rv-sort-ta", "panel-sort-type-asc", SortOrder::TypeAsc),
        ("rv-sort-td", "panel-sort-type-desc", SortOrder::TypeDesc),
    ];
    let mut grid = div().flex().flex_wrap().gap_1();
    for &(id, key, order) in OPTIONS {
        grid = grid.child(action_button(
            id,
            tr.t(key),
            snap.document.sort_order == order,
            palette,
            UiAction::Dispatch(Command::SetSortOrder(order)),
            cx,
        ));
    }
    grid.into_any_element()
}

fn render_slideshow_panel(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let mut row = div().flex().flex_wrap().gap_1();
    for secs in 1_u8..=9 {
        let active =
            snap.playback.slideshow.active && snap.playback.slideshow.interval_secs == secs;
        row = row.child(action_button(
            format!("rv-ss-{secs}"),
            tr.t_args(
                "panel-slideshow-interval",
                &[("secs", FluentValue::from(secs.to_string()))],
            ),
            active,
            palette,
            UiAction::Dispatch(Command::SlideshowStart {
                interval_secs: secs,
            }),
            cx,
        ));
    }
    row = row.child(action_button(
        "rv-ss-stop",
        tr.t("panel-slideshow-stop"),
        !snap.playback.slideshow.active,
        palette,
        UiAction::Dispatch(Command::SlideshowStop),
        cx,
    ));
    let toggles = div()
        .flex()
        .flex_col()
        .gap_1()
        .child(checkbox_row(
            "rv-ss-repeat",
            tr.t("panel-slideshow-repeat"),
            snap.config.slideshow_repeat,
            palette,
            UiAction::Dispatch(Command::SetSlideshowRepeat(!snap.config.slideshow_repeat)),
            cx,
        ))
        .child(checkbox_row(
            "rv-ss-shuffle",
            tr.t("panel-slideshow-shuffle"),
            snap.config.slideshow_shuffle,
            palette,
            UiAction::Dispatch(Command::SetSlideshowShuffle(!snap.config.slideshow_shuffle)),
            cx,
        ));
    const TRANSITIONS: &[(&str, &str, SlideshowTransition)] = &[
        (
            "rv-ss-transition-none",
            "panel-slideshow-transition-none",
            SlideshowTransition::None,
        ),
        (
            "rv-ss-transition-fade",
            "panel-slideshow-transition-fade",
            SlideshowTransition::Fade,
        ),
        (
            "rv-ss-transition-slide",
            "panel-slideshow-transition-slide",
            SlideshowTransition::Slide,
        ),
        (
            "rv-ss-transition-flip",
            "panel-slideshow-transition-flip",
            SlideshowTransition::Flip,
        ),
    ];
    let mut transitions = div().flex().flex_wrap().gap_1();
    for &(id, label_key, transition) in TRANSITIONS {
        transitions = transitions.child(action_button(
            id,
            tr.t(label_key),
            snap.config.slideshow_transition == transition,
            palette,
            UiAction::Dispatch(Command::SetSlideshowTransition(transition)),
            cx,
        ));
    }
    let transition_selector = div()
        .flex()
        .flex_col()
        .gap_1()
        .child(tr.t("panel-slideshow-transition"))
        .child(transitions);
    let status = if snap.playback.slideshow.active {
        tr.t_args(
            "panel-slideshow-playing",
            &[(
                "secs",
                FluentValue::from(snap.playback.slideshow.interval_secs.to_string()),
            )],
        )
    } else {
        tr.t("panel-slideshow-stopped")
    };
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(status)
        .child(row)
        .child(toggles)
        .child(transition_selector)
        .into_any_element()
}
