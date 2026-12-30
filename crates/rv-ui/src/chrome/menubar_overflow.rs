// SPDX-License-Identifier: GPL-3.0-only
//! Responsive overflow (`...`) item tracking, width estimation, and dropdown rendering
//! for the top menubar.

use gpui::{AnyElement, Context, div, prelude::*, px, rgb};
use rv_core::{Command, ViewSnapshot};

use super::context_menu::clamp_menu_position;
use super::menubar::{MENUBAR_HEIGHT, panel_hdr, visible_menu_items};
use super::titlebar::TITLEBAR_HEIGHT;
use super::{ChromeFrameParams, overflow_button_base, panel_zoom, stop_mouse_down};
use crate::i18n::Translator;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, TopPanelKind, UiAction};

const MENUBAR_PADDING_X: f32 = 16.0;
const MENUBAR_OUTER_GAP: f32 = 8.0;
const MENUBAR_ITEM_GAP: f32 = 4.0;
// Conservative worst-case button widths at 12px font size (px_2 = 16px horizontal padding).
const MENU_LEFT_GROUP_WIDTH: f32 = 44.0 + 4.0 + 44.0 + 4.0 + 37.0;
const MENU_W_BOOKMARKS: f32 = 79.0;
const MENU_W_GROUP: f32 = 51.0;
const MENU_W_ZOOM: f32 = 44.0;
const MENU_W_HDR: f32 = 78.0;
const MENU_W_IMAGE: f32 = 51.0;
const MENU_W_SLIDESHOW: f32 = 79.0;
const MENU_W_COPY_TO: f32 = 65.0;
const MENU_W_PIN: f32 = 40.0;
const MENU_W_OVERFLOW: f32 = 30.0;
const MENU_OVERFLOW_MAX_WIDTH: f32 = 180.0;
const MENU_OVERFLOW_ROW_HEIGHT: f32 = 28.0;
const MENU_OVERFLOW_PAD_Y: f32 = 12.0;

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
    let i_dot = !snap.effects.is_identity();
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
        M::HdrToggle => {
            let active =
                panel_hdr::hdr_button_is_active(&ui.hdr_display_caps, snap.config.hdr_output_mode)
                    || ui.active_top_panel == Some(P::Hdr);
            let label =
                panel_hdr::hdr_menu_label(&ui.hdr_display_caps, snap.config.hdr_output_mode, tr);
            (
                "rv-menu-ov-hdr",
                label,
                active,
                false,
                UiAction::ToggleTopPanel(P::Hdr),
            )
        }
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
