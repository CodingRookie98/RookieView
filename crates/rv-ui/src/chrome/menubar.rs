// SPDX-License-Identifier: GPL-3.0-only
//! Top responsive menubar (no wrapping, whole-item hiding by viewport width) and top-right
//! settings/utility panels (`Bookmarks`, `Group`, `Zoom`, `Image`, `Slideshow`, `Copy to`).

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, MouseButton, div, prelude::*, px, rgb};
use rv_core::{Command, OverlayState, SlideshowTransition, SortOrder, ViewSnapshot};

use super::context_menu::clamp_menu_position;
use super::panel_image;
use super::panel_zoom;
use super::titlebar::TITLEBAR_HEIGHT;
use super::{
    ChromeFrameParams, action_button, icon_action_button, overflow_button_base, stop_mouse_down,
    with_active_dot,
};
use crate::i18n::Translator;
use crate::icons::UiIcon;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, TopPanelKind, UiAction};
use crate::widgets::checkbox::checkbox_row;

pub(super) const MENUBAR_HEIGHT: f32 = 28.0;
const MENUBAR_PADDING_X: f32 = 16.0;
const MENUBAR_OUTER_GAP: f32 = 8.0;
const MENUBAR_ITEM_GAP: f32 = 4.0;
// Conservative worst-case button widths at 12px font size (px_2 = 16px horizontal padding).
const MENU_LEFT_GROUP_WIDTH: f32 = 44.0 + 4.0 + 44.0 + 4.0 + 37.0;
const MENU_W_BOOKMARKS: f32 = 79.0;
const MENU_W_GROUP: f32 = 51.0;
const MENU_W_ZOOM: f32 = 44.0;
const MENU_W_HDR: f32 = 72.0;
const MENU_W_IMAGE: f32 = 51.0;
const MENU_W_SLIDESHOW: f32 = 79.0;
const MENU_W_COPY_TO: f32 = 65.0;
const MENU_W_PIN: f32 = 40.0;
const MENU_W_OVERFLOW: f32 = 30.0;
const MENU_OVERFLOW_MAX_WIDTH: f32 = 180.0;
const MENU_OVERFLOW_ROW_HEIGHT: f32 = 28.0;
const MENU_OVERFLOW_PAD_Y: f32 = 12.0;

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

/// Right-hand menubar actions eligible to fold into the responsive `...` overflow dropdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuOverflowItem {
    Bookmarks,
    GroupSort,
    Zoom,
    HdrToggle,
    Image,
    Slideshow,
    CopyToFolder,
    Pin,
}

/// Compute which right-group menubar items remain visible at `view_w` without wrapping.
pub fn visible_menu_items(view_w: f32) -> MenuVisibility {
    let [bookmarks, group, zoom, hdr, image, slideshow, copy_to, pin] = if view_w >= 900.0 {
        [true, true, true, true, true, true, true, true]
    } else if view_w >= 720.0 {
        [false, true, true, true, true, true, true, true]
    } else if view_w >= 560.0 {
        [false, false, false, true, true, true, true, true]
    } else if view_w >= 400.0 {
        [false, false, false, false, false, true, true, true]
    } else {
        [false, false, true, false, false, false, false, true]
    };
    MenuVisibility {
        bookmarks,
        group,
        zoom,
        hdr,
        image,
        slideshow,
        copy_to,
        pin,
    }
}

/// Return every right-hand menubar item hidden at `view_w` in toolbar order.
pub fn hidden_menu_items(view_w: f32) -> Vec<MenuOverflowItem> {
    let vis = visible_menu_items(view_w);
    [
        (vis.bookmarks, MenuOverflowItem::Bookmarks),
        (vis.group, MenuOverflowItem::GroupSort),
        (vis.zoom, MenuOverflowItem::Zoom),
        (vis.hdr, MenuOverflowItem::HdrToggle),
        (vis.image, MenuOverflowItem::Image),
        (vis.slideshow, MenuOverflowItem::Slideshow),
        (vis.copy_to, MenuOverflowItem::CopyToFolder),
        (vis.pin, MenuOverflowItem::Pin),
    ]
    .into_iter()
    .filter_map(|(shown, item)| (!shown).then_some(item))
    .collect()
}

/// Conservative estimated width of the top menubar contents (including overflow `...`) at `view_w`.
pub fn estimated_menubar_width(view_w: f32) -> f32 {
    let vis = visible_menu_items(view_w);
    let flags = [
        (vis.bookmarks, MENU_W_BOOKMARKS),
        (vis.group, MENU_W_GROUP),
        (vis.zoom, MENU_W_ZOOM),
        (vis.hdr, MENU_W_HDR),
        (vis.image, MENU_W_IMAGE),
        (vis.slideshow, MENU_W_SLIDESHOW),
        (vis.copy_to, MENU_W_COPY_TO),
        (vis.pin, MENU_W_PIN),
        (!hidden_menu_items(view_w).is_empty(), MENU_W_OVERFLOW),
    ];
    let (count, sum) = flags
        .into_iter()
        .filter(|(shown, _)| *shown)
        .fold((0usize, 0.0_f32), |(n, acc), (_, w)| (n + 1, acc + w));
    let right_w = sum + count.saturating_sub(1) as f32 * MENUBAR_ITEM_GAP;
    MENUBAR_PADDING_X + MENU_LEFT_GROUP_WIDTH + MENUBAR_OUTER_GAP + right_w
}

/// Compute viewport-clamped `(left, top, width)` for the top menubar overflow dropdown.
pub fn menu_overflow_position(view_w: f32, view_h: f32, item_count: usize) -> (f32, f32, f32) {
    let vw = if view_w.is_finite() {
        view_w.max(0.0)
    } else {
        0.0
    };
    let vh = if view_h.is_finite() {
        view_h.max(0.0)
    } else {
        0.0
    };
    let width = (vw - 8.0).clamp(0.0, MENU_OVERFLOW_MAX_WIDTH);
    let desired_x = vw - width - 8.0;
    let desired_y = TITLEBAR_HEIGHT + MENUBAR_HEIGHT + 2.0;
    let est_h = (item_count as f32 * MENU_OVERFLOW_ROW_HEIGHT + MENU_OVERFLOW_PAD_Y).max(36.0);
    let max_h = (vh - desired_y - 4.0).max(60.0);
    let (left, top) = clamp_menu_position(desired_x, desired_y, width, est_h.min(max_h), vw, vh);
    (left, top, width)
}

pub(super) fn render_menubar(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    params: ChromeFrameParams<'_>,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let vis = visible_menu_items(params.view_w);
    let hidden = hidden_menu_items(params.view_w);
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
        let zoom_btn = action_button(
            "rv-menu-zoom",
            tr.t("menu-zoom"),
            ui.active_top_panel == Some(TopPanelKind::Zoom),
            palette,
            UiAction::ToggleTopPanel(TopPanelKind::Zoom),
            cx,
        );
        let show = panel_zoom::zoom_lock_indicator_visible(snap.effects.zoom_lock);
        right = right.child(with_active_dot(
            zoom_btn,
            "rv-menu-zoom-active-dot",
            show,
            palette,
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
        let image_btn = action_button(
            "rv-menu-image",
            tr.t("menu-image"),
            ui.active_top_panel == Some(TopPanelKind::Image),
            palette,
            UiAction::ToggleTopPanel(TopPanelKind::Image),
            cx,
        );
        let show = panel_image::image_adjustments_indicator_visible(snap.effects.adjustments);
        right = right.child(with_active_dot(
            image_btn,
            "rv-menu-image-active-dot",
            show,
            palette,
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
    if !hidden.is_empty() {
        let show = (!vis.zoom && panel_zoom::zoom_lock_indicator_visible(snap.effects.zoom_lock))
            || (!vis.image
                && panel_image::image_adjustments_indicator_visible(snap.effects.adjustments))
            || (!vis.slideshow && snap.playback.slideshow.active);
        let ov_btn = action_button(
            "rv-menu-overflow",
            "...",
            ui.menu_overflow_open,
            palette,
            UiAction::ToggleMenuOverflow,
            cx,
        );
        right = right.child(with_active_dot(
            ov_btn,
            "rv-menu-overflow-active-dot",
            show,
            palette,
        ));
    }

    stop_mouse_down(div().id("rv-menubar").occlude())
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

pub(super) fn render_menu_overflow_menu(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    params: ChromeFrameParams<'_>,
    cx: &mut Context<ViewerShell>,
) -> Option<AnyElement> {
    if !ui.menu_overflow_open {
        return None;
    }
    let hidden = hidden_menu_items(params.view_w);
    if hidden.is_empty() {
        return None;
    }
    let tr = params.translator;
    let palette = params.palette;
    let (left, top, width) = menu_overflow_position(params.view_w, params.view_h, hidden.len());
    let max_h = (params.view_h - top - 4.0).max(60.0);

    let mut menu = stop_mouse_down(div().id("rv-menu-overflow-menu").occlude())
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(width))
        .max_h(px(max_h))
        .overflow_y_scroll()
        .p_1()
        .rounded_lg()
        .bg(rgb(palette.surface_bg))
        .border_1()
        .border_color(rgb(palette.surface_border))
        .shadow_lg()
        .flex()
        .flex_col()
        .gap_1();

    for item in hidden {
        let (id, label, active, dot, action) = overflow_spec(item, snap, ui, tr);
        menu = menu.child(overflow_menu_item(
            id, label, active, dot, palette, action, cx,
        ));
    }

    Some(menu.into_any_element())
}

fn overflow_spec(
    item: MenuOverflowItem,
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    tr: &Translator,
) -> (&'static str, String, bool, bool, UiAction) {
    use MenuOverflowItem as M;
    use TopPanelKind as P;
    let panel = |id, key, kind, active_extra, dot| {
        let active = ui.active_top_panel == Some(kind) || active_extra;
        (id, tr.t(key), active, dot, UiAction::ToggleTopPanel(kind))
    };
    let z_dot = panel_zoom::zoom_lock_indicator_visible(snap.effects.zoom_lock);
    let i_dot = panel_image::image_adjustments_indicator_visible(snap.effects.adjustments);
    match item {
        M::Bookmarks => panel(
            "rv-menu-ov-bookmarks",
            "menu-bookmarks",
            P::Bookmarks,
            false,
            false,
        ),
        M::GroupSort => panel("rv-menu-ov-group", "menu-group", P::GroupSort, false, false),
        M::Zoom => panel("rv-menu-ov-zoom", "menu-zoom", P::Zoom, false, z_dot),
        M::Image => panel("rv-menu-ov-image", "menu-image", P::Image, false, i_dot),
        M::Slideshow => panel(
            "rv-menu-ov-slideshow",
            "menu-slideshow",
            P::Slideshow,
            snap.playback.slideshow.active,
            false,
        ),
        M::CopyToFolder => panel(
            "rv-menu-ov-copy-to",
            "menu-copy-to",
            P::CopyToFolder,
            false,
            false,
        ),
        M::HdrToggle => (
            "rv-menu-ov-hdr",
            tr.t(if ui.hdr_preview_checked {
                "menu-hdr-checked"
            } else {
                "menu-hdr-unchecked"
            }),
            ui.hdr_preview_checked,
            false,
            UiAction::ToggleHdrPreview,
        ),
        M::Pin => (
            "rv-menu-ov-pin",
            tr.t("menu-pin"),
            snap.chrome.always_on_top,
            false,
            UiAction::Dispatch(Command::ToggleAlwaysOnTop),
        ),
    }
}

fn overflow_menu_item(
    id: &'static str,
    label: String,
    active: bool,
    indicator_visible: bool,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let mut row = overflow_button_base(id, active, palette, action, cx)
        .w_full()
        .text_xs()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(label);
    if indicator_visible {
        row = row.child(
            div()
                .flex_shrink_0()
                .size(px(6.0))
                .rounded_full()
                .bg(rgb(palette.progress_fill_bg)),
        );
    }
    row.into_any_element()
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
