// SPDX-License-Identifier: GPL-3.0-only
//! Bottom centered floating hover control pill bar (`130px` zone + `150ms` leave grace).

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, div, prelude::*, px, rgb, rgba};
use rv_core::{Command, ViewSnapshot};

use super::{
    ChromeFrameParams, action_button, icon_action_button, overflow_button_base, stop_mouse_down,
};
use crate::icons::{UiIcon, icon};
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, UiAction, UiModalKind};
use crate::widgets::button::ButtonVariant;

/// Horizontal inset of the scrubber track from each window edge.
pub const SCRUBBER_SIDE_MARGIN: f32 = 24.0;
/// Height of the visible scrubber track.
pub const SCRUBBER_TRACK_HEIGHT: f32 = 6.0;
/// Distance from the bottom window edge to the bottom of the scrubber track.
pub const SCRUBBER_BOTTOM_OFFSET: f32 = 68.0;
/// Extra pointer hit padding above and below the visible scrubber track.
pub const SCRUBBER_HIT_PADDING: f32 = 8.0;
/// Minimum bottom offset for the hover-bar overflow popover so it clears the pill and scrubber.
pub const HOVER_BAR_OVERFLOW_BOTTOM: f32 = 78.0;

const HB_SIDE_MARGIN: f32 = 8.0;
const HB_OVERFLOW_MAX_WIDTH: f32 = 220.0;
// Conservative worst-case button widths at 12px font size (px_2 = 16px horizontal padding).
const HB_W_OPEN: f32 = 46.0;
const HB_W_SELECT: f32 = 61.0;
const HB_W_ICON: f32 = 30.0;
const HB_W_1TO1: f32 = 39.0;
const HB_W_PCT: f32 = 54.0;
const HB_W_LOCK: f32 = 61.0;
const HB_W_OVERFLOW: f32 = 32.0;

/// Visibility flags for each bottom hover-bar control after responsive width pruning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoverBarVisibility {
    pub open: bool,
    pub select: bool,
    pub zoom_out: bool,
    pub zoom_1to1: bool,
    pub zoom_in: bool,
    pub rotate: bool,
    pub prev: bool,
    pub next: bool,
    pub preset_down: bool,
    pub preset_pct: bool,
    pub preset_up: bool,
    pub lock: bool,
    pub overflow: bool,
}

/// Unique semantic bottom hover-bar actions covered by visible buttons or the `...` popover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoverBarOverflowItem {
    Open,
    Select,
    ZoomOut,
    ZoomActualSize,
    ZoomIn,
    ZoomFitPct,
    RotateCw,
    NavPrev,
    NavNext,
    ToggleLock,
}

fn hb_vis(file: bool, zoom: bool, preset: bool, lock: bool, ov: bool) -> HoverBarVisibility {
    HoverBarVisibility {
        open: file,
        select: file,
        zoom_out: zoom,
        zoom_1to1: zoom,
        zoom_in: zoom,
        rotate: true,
        prev: true,
        next: true,
        preset_down: preset,
        preset_pct: preset,
        preset_up: preset,
        lock,
        overflow: ov,
    }
}

/// Compute which bottom hover-bar controls stay visible at `view_w` without clipping.
pub fn visible_hover_bar_items(view_w: f32) -> HoverBarVisibility {
    if view_w >= 680.0 {
        hb_vis(true, true, true, true, false)
    } else if view_w >= 560.0 {
        hb_vis(true, true, false, true, true)
    } else if view_w >= 420.0 {
        hb_vis(false, true, false, true, true)
    } else if view_w >= 336.0 {
        hb_vis(false, true, false, false, true)
    } else {
        hb_vis(false, false, false, false, true)
    }
}

/// Return every unique semantic hover-bar action not directly visible on the bar.
pub fn hidden_hover_bar_items(vis: HoverBarVisibility) -> Vec<HoverBarOverflowItem> {
    use HoverBarOverflowItem as I;
    [
        (vis.open, I::Open),
        (vis.select, I::Select),
        (vis.zoom_out || vis.preset_down, I::ZoomOut),
        (vis.zoom_1to1, I::ZoomActualSize),
        (vis.zoom_in || vis.preset_up, I::ZoomIn),
        (vis.preset_pct, I::ZoomFitPct),
        (vis.rotate, I::RotateCw),
        (vis.prev, I::NavPrev),
        (vis.next, I::NavNext),
        (vis.lock, I::ToggleLock),
    ]
    .into_iter()
    .filter_map(|(shown, item)| (!shown).then_some(item))
    .collect()
}

fn push_group(groups: &mut Vec<f32>, items: &[(bool, f32)]) {
    let (n, sum) = items
        .iter()
        .filter(|(s, _)| *s)
        .fold((0usize, 0.0_f32), |(n, a), (_, w)| (n + 1, a + *w));
    if n > 0 {
        groups.push(sum + (n - 1) as f32 * 4.0);
    }
}

/// Conservative estimated rendered width of the bottom hover bar pill at `view_w`.
pub fn estimated_hover_bar_width(view_w: f32) -> f32 {
    let v = visible_hover_bar_items(view_w);
    let mut g = Vec::new();
    push_group(&mut g, &[(v.open, HB_W_OPEN), (v.select, HB_W_SELECT)]);
    push_group(
        &mut g,
        &[
            (v.zoom_out, HB_W_ICON),
            (v.zoom_1to1, HB_W_1TO1),
            (v.zoom_in, HB_W_ICON),
        ],
    );
    push_group(&mut g, &[(v.rotate, HB_W_ICON)]);
    push_group(&mut g, &[(v.prev, HB_W_ICON), (v.next, HB_W_ICON)]);
    push_group(
        &mut g,
        &[
            (v.preset_down, HB_W_ICON),
            (v.preset_pct, HB_W_PCT),
            (v.preset_up, HB_W_ICON),
        ],
    );
    push_group(&mut g, &[(v.lock, HB_W_LOCK)]);
    push_group(&mut g, &[(v.overflow, HB_W_OVERFLOW)]);
    let (pad, gap) = if v.overflow { (16.0, 4.0) } else { (24.0, 8.0) };
    2.0 + pad + g.iter().sum::<f32>() + g.len().saturating_sub(1) as f32 * (1.0 + 2.0 * gap)
}

/// Compute viewport-clamped `(left, bottom, width)` for the hover-bar overflow popover.
pub fn hover_bar_overflow_position(
    view_w: f32,
    _view_h: f32,
    bar_w: f32,
    _n: usize,
) -> (f32, f32, f32) {
    let vw = if view_w.is_finite() {
        view_w.max(0.0)
    } else {
        0.0
    };
    let usable = (vw - 2.0 * HB_SIDE_MARGIN).max(0.0);
    let width = usable.min(HB_OVERFLOW_MAX_WIDTH);
    let safe_bar = if bar_w.is_finite() {
        bar_w.clamp(0.0, usable)
    } else {
        0.0
    };
    let bar_right = ((vw + safe_bar) * 0.5).min((vw - HB_SIDE_MARGIN).max(0.0));
    let max_left = (vw - width - HB_SIDE_MARGIN).max(HB_SIDE_MARGIN);
    (
        (bar_right - width).clamp(HB_SIDE_MARGIN, max_left),
        HOVER_BAR_OVERFLOW_BOTTOM,
        width,
    )
}

/// Map a window-space x coordinate to a scrubber list index in `0..len`.
pub fn scrubber_index_from_x(
    x: f32,
    track_left: f32,
    track_width: f32,
    len: usize,
) -> Option<usize> {
    if len == 0
        || !x.is_finite()
        || !track_left.is_finite()
        || !track_width.is_finite()
        || track_width <= 0.0
    {
        return None;
    }
    if len == 1 {
        return Some(0);
    }
    let fraction = ((x - track_left) / track_width).clamp(0.0, 1.0);
    Some(((fraction * (len - 1) as f32).round() as usize).min(len - 1))
}

/// Progress fill fraction for the scrubber at `current_index` in a list of `len`.
pub fn scrubber_fill_fraction(current_index: usize, len: usize) -> f32 {
    if len <= 1 {
        0.0
    } else {
        (current_index as f32 / (len - 1) as f32).clamp(0.0, 1.0)
    }
}

/// Return the index to dispatch only when it differs from the last dispatched index.
pub fn scrubber_jump_needed(last_dispatched: Option<usize>, target_index: usize) -> Option<usize> {
    (last_dispatched != Some(target_index)).then_some(target_index)
}

/// Whether window-space `(x, y)` falls inside the scrubber track hit band.
pub fn scrubber_hit_test(x: f32, y: f32, view_w: f32, view_h: f32) -> bool {
    if !x.is_finite() || !y.is_finite() || !view_w.is_finite() || !view_h.is_finite() {
        return false;
    }
    let track_w = view_w - 2.0 * SCRUBBER_SIDE_MARGIN;
    if track_w <= 0.0 {
        return false;
    }
    let in_x = (SCRUBBER_SIDE_MARGIN..=SCRUBBER_SIDE_MARGIN + track_w).contains(&x);
    let lo = SCRUBBER_BOTTOM_OFFSET - SCRUBBER_HIT_PADDING;
    let hi = SCRUBBER_BOTTOM_OFFSET + SCRUBBER_TRACK_HEIGHT + SCRUBBER_HIT_PADDING;
    in_x && (lo..=hi).contains(&(view_h - y))
}

pub(super) fn render_scrubber(
    snap: &ViewSnapshot<'_>,
    view_w: f32,
    p: &ThemePalette,
) -> Option<AnyElement> {
    let len = snap.document.files.len();
    let track_w = view_w - 2.0 * SCRUBBER_SIDE_MARGIN;
    if len <= 1 || !view_w.is_finite() || track_w <= 0.0 {
        return None;
    }
    let fill_w = (track_w * scrubber_fill_fraction(snap.document.current_index.unwrap_or(0), len))
        .clamp(0.0, track_w);
    let fill = div()
        .id("rv-scrubber-fill")
        .h_full()
        .w(px(fill_w))
        .rounded_full()
        .bg(rgb(p.progress_fill_bg));
    Some(
        div()
            .id("rv-scrubber")
            .absolute()
            .left(px(SCRUBBER_SIDE_MARGIN))
            .bottom(px(SCRUBBER_BOTTOM_OFFSET))
            .w(px(track_w))
            .h(px(SCRUBBER_TRACK_HEIGHT))
            .rounded_full()
            .bg(rgb(p.progress_track_bg))
            .overflow_hidden()
            .child(fill)
            .into_any_element(),
    )
}

fn push_row(out: &mut Vec<AnyElement>, children: Vec<AnyElement>) {
    if !children.is_empty() {
        out.push(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap_1()
                .children(children)
                .into_any_element(),
        );
    }
}

fn zoom_pair(zoom: f32) -> (f32, f32) {
    (
        (zoom / 1.15).clamp(0.05, 120.0),
        (zoom * 1.15).clamp(0.05, 120.0),
    )
}

fn hb_ic(
    id: &'static str,
    g: UiIcon,
    cmd: Command,
    p: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    icon_action_button(id, g, 14.0, false, p, UiAction::Dispatch(cmd), cx)
}

fn ov_text(
    id: &'static str,
    label: String,
    active: bool,
    full: bool,
    act: UiAction,
    p: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let el = overflow_button_base(id, active, p, act, cx)
        .text_xs()
        .child(label);
    if full {
        el.w_full().into_any_element()
    } else {
        el.into_any_element()
    }
}

fn ov_icon(
    id: &'static str,
    g: UiIcon,
    cmd: Command,
    p: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let c = ButtonVariant::Default.colors(p).text;
    overflow_button_base(id, false, p, UiAction::Dispatch(cmd), cx)
        .flex()
        .items_center()
        .justify_center()
        .child(icon(g, 14.0, c))
        .into_any_element()
}

pub(super) fn render_hover_bar(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    params: ChromeFrameParams<'_>,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let v = visible_hover_bar_items(params.view_w);
    let (tr, p) = (params.translator, params.palette);
    let zoom = snap.viewport.zoom();
    let (z_out, z_in) = zoom_pair(zoom);
    let pct = tr.t_args(
        "hover-zoom-pct",
        &[(
            "pct",
            FluentValue::from(((zoom * 100.0).round() as u32).to_string()),
        )],
    );
    let lock_lbl = tr.t(if snap.chrome.lock_hover_bar {
        "hover-locked"
    } else {
        "hover-lock"
    });
    let mut groups = Vec::new();
    let mut file = Vec::new();
    if v.open {
        file.push(action_button(
            "rv-hb-open",
            tr.t("hover-open"),
            false,
            p,
            UiAction::Dispatch(Command::RequestOpenFileDialog),
            cx,
        ));
    }
    if v.select {
        file.push(action_button(
            "rv-hb-select",
            tr.t("hover-select"),
            false,
            p,
            UiAction::OpenModal(UiModalKind::FileNavigator),
            cx,
        ));
    }
    push_row(&mut groups, file);
    let mut z = Vec::new();
    if v.zoom_out {
        z.push(hb_ic(
            "rv-hb-zout",
            UiIcon::Minus,
            Command::ViewZoomTo(z_out),
            p,
            cx,
        ));
    }
    if v.zoom_1to1 {
        z.push(action_button(
            "rv-hb-1to1",
            "1:1",
            (zoom - 1.0).abs() < 0.01,
            p,
            UiAction::Dispatch(Command::ViewActualSize),
            cx,
        ));
    }
    if v.zoom_in {
        z.push(hb_ic(
            "rv-hb-zin",
            UiIcon::Plus,
            Command::ViewZoomTo(z_in),
            p,
            cx,
        ));
    }
    push_row(&mut groups, z);
    if v.rotate {
        groups.push(hb_ic(
            "rv-hb-rotate",
            UiIcon::RotateCw,
            Command::RotateCw,
            p,
            cx,
        ));
    }
    let mut nav = Vec::new();
    if v.prev {
        nav.push(hb_ic(
            "rv-hb-prev",
            UiIcon::ChevronLeft,
            Command::NavPrev,
            p,
            cx,
        ));
    }
    if v.next {
        nav.push(hb_ic(
            "rv-hb-next",
            UiIcon::ChevronRight,
            Command::NavNext,
            p,
            cx,
        ));
    }
    push_row(&mut groups, nav);
    let mut pre = Vec::new();
    if v.preset_down {
        pre.push(hb_ic(
            "rv-hb-preset-down",
            UiIcon::Minus,
            Command::ViewZoomTo(z_out),
            p,
            cx,
        ));
    }
    if v.preset_pct {
        pre.push(action_button(
            "rv-hb-preset-pct",
            pct,
            false,
            p,
            UiAction::Dispatch(Command::ViewFit),
            cx,
        ));
    }
    if v.preset_up {
        pre.push(hb_ic(
            "rv-hb-preset-up",
            UiIcon::Plus,
            Command::ViewZoomTo(z_in),
            p,
            cx,
        ));
    }
    push_row(&mut groups, pre);
    if v.lock {
        groups.push(action_button(
            "rv-hb-lock",
            lock_lbl,
            snap.chrome.lock_hover_bar,
            p,
            UiAction::Dispatch(Command::ToggleLockHoverBar),
            cx,
        ));
    }
    if v.overflow {
        groups.push(action_button(
            "rv-hb-overflow",
            "...",
            ui.hover_bar_overflow_open,
            p,
            UiAction::ToggleHoverBarOverflow,
            cx,
        ));
    }
    let mut bar = stop_mouse_down(div().id("rv-hover-bar").occlude())
        .max_w(px((params.view_w - 2.0 * HB_SIDE_MARGIN).clamp(0.0, 980.0)))
        .py_2()
        .rounded_full()
        .bg(rgba(p.hover_bar_rgba))
        .border_1()
        .border_color(rgb(p.surface_border))
        .shadow_lg()
        .overflow_hidden()
        .flex()
        .items_center()
        .on_hover(
            cx.listener(|this, hovered: &bool, _, cx| this.set_hover_bar_hovered(*hovered, cx)),
        );
    bar = if v.overflow {
        bar.px_2().gap_1()
    } else {
        bar.px_3().gap_2()
    };
    for (i, g) in groups.into_iter().enumerate() {
        if i > 0 {
            bar = bar.child(
                div()
                    .flex_shrink_0()
                    .w(px(1.0))
                    .h(px(16.0))
                    .bg(rgb(p.surface_divider)),
            );
        }
        bar = bar.child(g);
    }
    div()
        .id("rv-hover-bar-anchor")
        .absolute()
        .bottom(px(20.0))
        .left(px(0.0))
        .w_full()
        .flex()
        .justify_center()
        .child(bar)
        .into_any_element()
}

/// Render the hover-safe overflow popover anchored above the bottom hover bar.
pub(super) fn render_hover_bar_overflow_menu(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    params: ChromeFrameParams<'_>,
    cx: &mut Context<ViewerShell>,
) -> Option<AnyElement> {
    use HoverBarOverflowItem as I;
    if !ui.hover_bar_overflow_open {
        return None;
    }
    let hidden = hidden_hover_bar_items(visible_hover_bar_items(params.view_w));
    if hidden.is_empty() {
        return None;
    }
    let (tr, p) = (params.translator, params.palette);
    let zoom = snap.viewport.zoom();
    let (z_out, z_in) = zoom_pair(zoom);
    let pct = tr.t_args(
        "hover-zoom-pct",
        &[(
            "pct",
            FluentValue::from(((zoom * 100.0).round() as u32).to_string()),
        )],
    );
    let (left, bottom, width) = hover_bar_overflow_position(
        params.view_w,
        params.view_h,
        estimated_hover_bar_width(params.view_w),
        hidden.len(),
    );
    let has = |it| hidden.contains(&it);
    let mut menu = stop_mouse_down(div().id("rv-hb-overflow-menu").occlude())
        .absolute()
        .left(px(left))
        .bottom(px(bottom))
        .w(px(width))
        .max_h(px((params.view_h - bottom - 8.0).max(60.0)))
        .overflow_y_scroll()
        .p_2()
        .rounded_lg()
        .bg(rgb(p.surface_bg))
        .border_1()
        .border_color(rgb(p.surface_border))
        .shadow_lg()
        .flex()
        .flex_col()
        .gap_1()
        .on_hover(
            cx.listener(|this, hovered: &bool, _, cx| this.set_hover_bar_hovered(*hovered, cx)),
        );
    if has(I::Open) {
        menu = menu.child(ov_text(
            "rv-hb-ov-open",
            tr.t("hover-open"),
            false,
            true,
            UiAction::Dispatch(Command::RequestOpenFileDialog),
            p,
            cx,
        ));
    }
    if has(I::Select) {
        menu = menu.child(ov_text(
            "rv-hb-ov-select",
            tr.t("hover-select"),
            false,
            true,
            UiAction::OpenModal(UiModalKind::FileNavigator),
            p,
            cx,
        ));
    }
    let mut z = Vec::new();
    if has(I::ZoomOut) {
        z.push(ov_icon(
            "rv-hb-ov-zout",
            UiIcon::Minus,
            Command::ViewZoomTo(z_out),
            p,
            cx,
        ));
    }
    if has(I::ZoomActualSize) {
        z.push(ov_text(
            "rv-hb-ov-1to1",
            "1:1".into(),
            (zoom - 1.0).abs() < 0.01,
            false,
            UiAction::Dispatch(Command::ViewActualSize),
            p,
            cx,
        ));
    }
    if has(I::ZoomIn) {
        z.push(ov_icon(
            "rv-hb-ov-zin",
            UiIcon::Plus,
            Command::ViewZoomTo(z_in),
            p,
            cx,
        ));
    }
    if has(I::ZoomFitPct) {
        z.push(ov_text(
            "rv-hb-ov-fit",
            pct,
            false,
            false,
            UiAction::Dispatch(Command::ViewFit),
            p,
            cx,
        ));
    }
    if !z.is_empty() {
        menu = menu.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(p.text_muted))
                        .child(tr.t("menu-zoom")),
                )
                .child(div().flex().items_center().gap_1().flex_wrap().children(z)),
        );
    }
    if has(I::RotateCw) {
        let c = ButtonVariant::Default.colors(p).text;
        menu = menu.child(
            overflow_button_base(
                "rv-hb-ov-rotate",
                false,
                p,
                UiAction::Dispatch(Command::RotateCw),
                cx,
            )
            .w_full()
            .text_xs()
            .flex()
            .items_center()
            .gap_2()
            .child(icon(UiIcon::RotateCw, 14.0, c))
            .child(tr.t("ctx-rotate-cw")),
        );
    }
    let mut nav = Vec::new();
    if has(I::NavPrev) {
        nav.push(ov_icon(
            "rv-hb-ov-prev",
            UiIcon::ChevronLeft,
            Command::NavPrev,
            p,
            cx,
        ));
    }
    if has(I::NavNext) {
        nav.push(ov_icon(
            "rv-hb-ov-next",
            UiIcon::ChevronRight,
            Command::NavNext,
            p,
            cx,
        ));
    }
    if !nav.is_empty() {
        menu = menu.child(div().flex().items_center().gap_1().children(nav));
    }
    if has(I::ToggleLock) {
        let lbl = tr.t(if snap.chrome.lock_hover_bar {
            "hover-locked"
        } else {
            "hover-lock"
        });
        menu = menu.child(ov_text(
            "rv-hb-ov-lock",
            lbl,
            snap.chrome.lock_hover_bar,
            true,
            UiAction::Dispatch(Command::ToggleLockHoverBar),
            p,
            cx,
        ));
    }
    Some(menu.into_any_element())
}
