// SPDX-License-Identifier: GPL-3.0-only
//! Top responsive menubar (no wrapping, whole-item hiding by viewport width) and top-right
//! settings/utility panels (`Bookmarks`, `Group`, `Zoom`, `Image`, `Slideshow`, `Copy to`).

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, MouseButton, div, prelude::*, px, rgb};
use rv_core::{Command, FitPolicy, OverlayState, ResampleFilterKind, SortOrder, ViewSnapshot};

use super::titlebar::TITLEBAR_HEIGHT;
use super::{ChromeFrameParams, action_button, icon_action_button};
use crate::i18n::Translator;
use crate::icons::UiIcon;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, TopPanelKind, UiAction};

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
        right = right.child(action_button(
            "rv-menu-zoom",
            tr.t("menu-zoom"),
            ui.active_top_panel == Some(TopPanelKind::Zoom),
            palette,
            UiAction::ToggleTopPanel(TopPanelKind::Zoom),
            cx,
        ));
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
        right = right.child(action_button(
            "rv-menu-image",
            tr.t("menu-image"),
            ui.active_top_panel == Some(TopPanelKind::Image),
            palette,
            UiAction::ToggleTopPanel(TopPanelKind::Image),
            cx,
        ));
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
            render_image_panel(snap, tr, palette, cx),
        ),
        TopPanelKind::Zoom => (
            tr.t("panel-title-zoom"),
            render_zoom_panel(snap, tr, palette, cx),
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

fn render_image_panel(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("panel-section-fit")),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .child(action_button(
                    "rv-fit-win",
                    tr.t("panel-fit-window"),
                    snap.fit_policy == FitPolicy::FitWindow,
                    palette,
                    UiAction::Dispatch(Command::SetFitPolicy(FitPolicy::FitWindow)),
                    cx,
                ))
                .child(action_button(
                    "rv-fit-w",
                    tr.t("panel-fit-width"),
                    snap.fit_policy == FitPolicy::FitWidth,
                    palette,
                    UiAction::Dispatch(Command::SetFitPolicy(FitPolicy::FitWidth)),
                    cx,
                ))
                .child(action_button(
                    "rv-fit-h",
                    tr.t("panel-fit-height"),
                    snap.fit_policy == FitPolicy::FitHeight,
                    palette,
                    UiAction::Dispatch(Command::SetFitPolicy(FitPolicy::FitHeight)),
                    cx,
                ))
                .child(action_button(
                    "rv-fit-100",
                    tr.t("panel-fit-actual"),
                    snap.fit_policy == FitPolicy::ActualSize,
                    palette,
                    UiAction::Dispatch(Command::SetFitPolicy(FitPolicy::ActualSize)),
                    cx,
                ))
                .child(action_button(
                    "rv-fit-stretch",
                    tr.t("panel-fit-stretch"),
                    snap.stretch_small,
                    palette,
                    UiAction::Dispatch(Command::ToggleStretchSmall),
                    cx,
                )),
        )
        .child(
            div()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("panel-section-reading-window")),
        )
        .child(crate::modes::render_mode_controls(snap, tr, palette, cx))
        .child(
            div()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("panel-section-resample")),
        )
        .child(
            div()
                .flex()
                .gap_1()
                .child(action_button(
                    "rv-res-bil",
                    tr.t("panel-resample-bilinear"),
                    snap.config.resample_filter == ResampleFilterKind::Bilinear,
                    palette,
                    UiAction::Dispatch(Command::SetResampleFilter(ResampleFilterKind::Bilinear)),
                    cx,
                ))
                .child(action_button(
                    "rv-res-bic",
                    tr.t("panel-resample-bicubic"),
                    snap.config.resample_filter == ResampleFilterKind::Bicubic,
                    palette,
                    UiAction::Dispatch(Command::SetResampleFilter(ResampleFilterKind::Bicubic)),
                    cx,
                ))
                .child(action_button(
                    "rv-res-lan",
                    tr.t("panel-resample-lanczos3"),
                    snap.config.resample_filter == ResampleFilterKind::Lanczos3,
                    palette,
                    UiAction::Dispatch(Command::SetResampleFilter(ResampleFilterKind::Lanczos3)),
                    cx,
                )),
        )
        .child(
            div()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("panel-section-transform")),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .child(action_button(
                    "rv-img-ccw",
                    tr.t("panel-transform-ccw"),
                    false,
                    palette,
                    UiAction::Dispatch(Command::RotateCcw),
                    cx,
                ))
                .child(action_button(
                    "rv-img-cw",
                    tr.t("panel-transform-cw"),
                    false,
                    palette,
                    UiAction::Dispatch(Command::RotateCw),
                    cx,
                ))
                .child(action_button(
                    "rv-img-180",
                    tr.t("panel-transform-180"),
                    false,
                    palette,
                    UiAction::Rotate180,
                    cx,
                ))
                .child(action_button(
                    "rv-img-fliph",
                    tr.t("panel-transform-flip-h"),
                    snap.transform.is_flip_horizontal(),
                    palette,
                    UiAction::Dispatch(Command::FlipHorizontal),
                    cx,
                ))
                .child(action_button(
                    "rv-img-flipv",
                    tr.t("panel-transform-flip-v"),
                    snap.transform.is_flip_vertical(),
                    palette,
                    UiAction::Dispatch(Command::FlipVertical),
                    cx,
                ))
                .child(action_button(
                    "rv-img-reset",
                    tr.t("panel-transform-reset"),
                    false,
                    palette,
                    UiAction::Dispatch(Command::ResetTransform),
                    cx,
                )),
        )
        .child(
            div()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("settings-theme-label")),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .child(action_button(
                    "rv-img-theme-sys",
                    tr.t("settings-theme-system"),
                    snap.config.theme == rv_core::ThemePreference::System,
                    palette,
                    UiAction::Dispatch(Command::SetTheme(rv_core::ThemePreference::System)),
                    cx,
                ))
                .child(action_button(
                    "rv-img-theme-dark",
                    tr.t("settings-theme-dark"),
                    snap.config.theme == rv_core::ThemePreference::Dark,
                    palette,
                    UiAction::Dispatch(Command::SetTheme(rv_core::ThemePreference::Dark)),
                    cx,
                ))
                .child(action_button(
                    "rv-img-theme-light",
                    tr.t("settings-theme-light"),
                    snap.config.theme == rv_core::ThemePreference::Light,
                    palette,
                    UiAction::Dispatch(Command::SetTheme(rv_core::ThemePreference::Light)),
                    cx,
                )),
        )
        .into_any_element()
}

fn render_zoom_panel(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let zoom = snap.viewport.zoom();
    let pct = (zoom * 100.0).round() as u32;
    let zoom_label = tr.t_args(
        "panel-zoom-current",
        &[("pct", FluentValue::from(pct.to_string()))],
    );
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(zoom_label)
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .child(action_button(
                    "rv-zoom-50",
                    "50%",
                    (zoom - 0.5).abs() < 0.01,
                    palette,
                    UiAction::Dispatch(Command::ViewZoomTo(0.5)),
                    cx,
                ))
                .child(action_button(
                    "rv-zoom-100",
                    "100%",
                    (zoom - 1.0).abs() < 0.01,
                    palette,
                    UiAction::Dispatch(Command::ViewActualSize),
                    cx,
                ))
                .child(action_button(
                    "rv-zoom-200",
                    "200%",
                    (zoom - 2.0).abs() < 0.01,
                    palette,
                    UiAction::Dispatch(Command::ViewZoomTo(2.0)),
                    cx,
                ))
                .child(action_button(
                    "rv-zoom-fit",
                    tr.t("panel-zoom-fit"),
                    snap.fit_policy == FitPolicy::FitWindow,
                    palette,
                    UiAction::Dispatch(Command::ViewFit),
                    cx,
                )),
        )
        .into_any_element()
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
        .into_any_element()
}
