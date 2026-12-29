// SPDX-License-Identifier: GPL-3.0-only
//! BL-080 narrow-window responsive overflow contracts for top menubar and bottom hover bar.

use fluent_bundle::FluentValue;
use rv_ui::chrome::{
    HOVER_BAR_OVERFLOW_BOTTOM, HoverBarOverflowItem, HoverBarVisibility, MenuOverflowItem,
    MenuVisibility, SCRUBBER_BOTTOM_OFFSET, SCRUBBER_TRACK_HEIGHT, estimated_hover_bar_width,
    estimated_menubar_width, hidden_hover_bar_items, hidden_menu_items,
    hover_bar_overflow_position, menu_overflow_position, visible_hover_bar_items,
    visible_menu_items,
};
use rv_ui::i18n::Translator;

const MENUBAR_SRC: &str = include_str!("../src/chrome/menubar.rs");
const MENUBAR_OVERFLOW_SRC: &str = include_str!("../src/chrome/menubar_overflow.rs");
const HOVER_BAR_SRC: &str = include_str!("../src/chrome/hover_bar.rs");
const CHROME_MOD_SRC: &str = include_str!("../src/chrome/mod.rs");
const SHELL_SRC: &str = include_str!("../src/shell.rs");
const SHELL_ACTIONS_SRC: &str = include_str!("../src/shell_actions.rs");
const SHELL_RENDER_SRC: &str = include_str!("../src/shell_render.rs");
const UI_ACTIONS_SRC: &str = include_str!("../src/ui_actions.rs");

const REQUIRED_WIDTHS: &[f32] = &[
    320.0, 348.0, 360.0, 480.0, 560.0, 680.0, 720.0, 900.0, 1280.0,
];

const ALL_MENU_ITEMS: &[MenuOverflowItem] = &[
    MenuOverflowItem::Bookmarks,
    MenuOverflowItem::GroupSort,
    MenuOverflowItem::Zoom,
    MenuOverflowItem::HdrToggle,
    MenuOverflowItem::Image,
    MenuOverflowItem::Slideshow,
    MenuOverflowItem::CopyToFolder,
    MenuOverflowItem::Pin,
];

const ALL_HOVER_BAR_ACTIONS: &[HoverBarOverflowItem] = &[
    HoverBarOverflowItem::Open,
    HoverBarOverflowItem::Select,
    HoverBarOverflowItem::ZoomOut,
    HoverBarOverflowItem::ZoomActualSize,
    HoverBarOverflowItem::ZoomIn,
    HoverBarOverflowItem::ZoomFitPct,
    HoverBarOverflowItem::RotateCw,
    HoverBarOverflowItem::NavPrev,
    HoverBarOverflowItem::NavNext,
    HoverBarOverflowItem::ToggleLock,
];

fn visible_menu_list(vis: MenuVisibility) -> Vec<MenuOverflowItem> {
    let mut items = Vec::new();
    if vis.bookmarks {
        items.push(MenuOverflowItem::Bookmarks);
    }
    if vis.group {
        items.push(MenuOverflowItem::GroupSort);
    }
    if vis.zoom {
        items.push(MenuOverflowItem::Zoom);
    }
    if vis.hdr {
        items.push(MenuOverflowItem::HdrToggle);
    }
    if vis.image {
        items.push(MenuOverflowItem::Image);
    }
    if vis.slideshow {
        items.push(MenuOverflowItem::Slideshow);
    }
    if vis.copy_to {
        items.push(MenuOverflowItem::CopyToFolder);
    }
    if vis.pin {
        items.push(MenuOverflowItem::Pin);
    }
    items
}

fn visible_hover_bar_action_list(vis: HoverBarVisibility) -> Vec<HoverBarOverflowItem> {
    let mut items = Vec::new();
    if vis.open {
        items.push(HoverBarOverflowItem::Open);
    }
    if vis.select {
        items.push(HoverBarOverflowItem::Select);
    }
    if vis.zoom_out || vis.preset_down {
        items.push(HoverBarOverflowItem::ZoomOut);
    }
    if vis.zoom_1to1 {
        items.push(HoverBarOverflowItem::ZoomActualSize);
    }
    if vis.zoom_in || vis.preset_up {
        items.push(HoverBarOverflowItem::ZoomIn);
    }
    if vis.preset_pct {
        items.push(HoverBarOverflowItem::ZoomFitPct);
    }
    if vis.rotate {
        items.push(HoverBarOverflowItem::RotateCw);
    }
    if vis.prev {
        items.push(HoverBarOverflowItem::NavPrev);
    }
    if vis.next {
        items.push(HoverBarOverflowItem::NavNext);
    }
    if vis.lock {
        items.push(HoverBarOverflowItem::ToggleLock);
    }
    items
}

#[test]
fn menubar_visible_and_overflow_partition_all_right_items_and_fit_width() {
    for &view_w in REQUIRED_WIDTHS {
        let visible = visible_menu_list(visible_menu_items(view_w));
        let hidden = hidden_menu_items(view_w);
        for &item in ALL_MENU_ITEMS {
            let in_vis = visible.contains(&item);
            let in_hid = hidden.contains(&item);
            assert!(
                in_vis != in_hid,
                "item {item:?} must be in exactly one of visible/overflow at {view_w}px (in_vis={in_vis}, in_hid={in_hid})"
            );
        }
        assert_eq!(visible.len() + hidden.len(), ALL_MENU_ITEMS.len());
        if view_w >= 900.0 {
            assert!(
                hidden.is_empty(),
                "wide menubar must not overflow at {view_w}px"
            );
        } else {
            assert!(
                !hidden.is_empty(),
                "narrow menubar must overflow at {view_w}px"
            );
        }
        let est_w = estimated_menubar_width(view_w);
        assert!(
            est_w <= view_w,
            "estimated menubar width {est_w} exceeds viewport width {view_w}"
        );
    }

    // Boundary transitions around every responsive breakpoint.
    for &(narrow, wide) in &[
        (399.9_f32, 400.0),
        (559.9, 560.0),
        (719.9, 720.0),
        (899.9, 900.0),
    ] {
        assert!(!hidden_menu_items(narrow).is_empty());
        assert!(estimated_menubar_width(wide) <= wide);
    }
    assert!(hidden_menu_items(900.0).is_empty());
}

#[test]
fn hover_bar_visible_and_overflow_cover_all_actions_and_fit_budget() {
    for &view_w in REQUIRED_WIDTHS {
        let vis = visible_hover_bar_items(view_w);
        let visible = visible_hover_bar_action_list(vis);
        let hidden = hidden_hover_bar_items(vis);
        for &action in ALL_HOVER_BAR_ACTIONS {
            let in_vis = visible.contains(&action);
            let in_hid = hidden.contains(&action);
            assert!(
                in_vis != in_hid,
                "action {action:?} must be in exactly one of visible/overflow at {view_w}px (in_vis={in_vis}, in_hid={in_hid})"
            );
        }
        assert_eq!(visible.len() + hidden.len(), ALL_HOVER_BAR_ACTIONS.len());
        if view_w >= 680.0 {
            assert!(
                !vis.overflow,
                "wide hover bar must omit overflow button at {view_w}px"
            );
            assert!(hidden.is_empty());
            assert!(vis.preset_down && vis.preset_pct && vis.preset_up);
        } else {
            assert!(
                vis.overflow,
                "narrow hover bar must show overflow button at {view_w}px"
            );
            assert!(!hidden.is_empty());
        }
        let est_w = estimated_hover_bar_width(view_w);
        let budget = view_w - 16.0;
        assert!(
            est_w <= budget,
            "estimated hover bar width {est_w} exceeds budget {budget} at {view_w}px"
        );
    }

    // Progressive folding checks including 348/360px (522/540 physical px @ 150% DPI).
    let vis_348 = visible_hover_bar_items(348.0);
    let vis_360 = visible_hover_bar_items(360.0);
    assert_eq!(vis_348, vis_360);
    assert!(vis_348.zoom_out && vis_348.zoom_1to1 && vis_348.zoom_in);
    assert!(vis_348.rotate && vis_348.prev && vis_348.next && vis_348.overflow);
    assert!(!vis_348.open && !vis_348.select && !vis_348.lock && !vis_348.preset_pct);

    let vis_320 = visible_hover_bar_items(320.0);
    assert!(vis_320.rotate && vis_320.prev && vis_320.next && vis_320.overflow);
    assert!(!vis_320.zoom_out && !vis_320.zoom_1to1 && !vis_320.zoom_in);

    for &(narrow, wide) in &[
        (335.9_f32, 336.0),
        (419.9, 420.0),
        (559.9, 560.0),
        (679.9, 680.0),
    ] {
        assert!(visible_hover_bar_items(narrow).overflow);
        assert!(estimated_hover_bar_width(narrow) <= narrow - 16.0);
        assert!(estimated_hover_bar_width(wide) <= wide - 16.0);
    }
    assert!(!visible_hover_bar_items(680.0).overflow);
}

#[test]
fn overflow_popover_positions_clamp_within_viewport_and_handle_degenerate_inputs() {
    const { assert!(HOVER_BAR_OVERFLOW_BOTTOM >= SCRUBBER_BOTTOM_OFFSET + SCRUBBER_TRACK_HEIGHT) };

    for &view_w in REQUIRED_WIDTHS {
        for view_h in [200.0_f32, 480.0, 800.0] {
            let menu_count = hidden_menu_items(view_w).len().max(1);
            let (ml, mt, mw) = menu_overflow_position(view_w, view_h, menu_count);
            assert!(
                ml >= 4.0 && mt >= 4.0,
                "menu pos below margin: ({ml}, {mt})"
            );
            assert!(
                ml + mw <= view_w - 4.0 + 1e-3,
                "menu clips right edge at {view_w}x{view_h}: left={ml} width={mw}"
            );
            assert!(mt <= view_h - 4.0 + 1e-3);

            let hb_count = hidden_hover_bar_items(visible_hover_bar_items(view_w))
                .len()
                .max(1);
            let bar_w = estimated_hover_bar_width(view_w);
            let (hl, hb, hw) = hover_bar_overflow_position(view_w, view_h, bar_w, hb_count);
            assert!(hl >= 8.0, "hover popover clips left at {view_w}: {hl}");
            assert!(
                hl + hw <= view_w - 8.0 + 1e-3,
                "hover popover clips right at {view_w}: left={hl} width={hw}"
            );
            assert!(hb >= HOVER_BAR_OVERFLOW_BOTTOM);
        }
    }

    for bad in [0.0_f32, -50.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let (ml, mt, mw) = menu_overflow_position(bad, bad, 7);
        assert!(ml.is_finite() && mt.is_finite() && mw.is_finite());
        let (hl, hb, hw) = hover_bar_overflow_position(bad, bad, bad, 7);
        assert!(hl.is_finite() && hb.is_finite() && hw.is_finite());
        let _ = visible_menu_items(bad);
        let _ = visible_hover_bar_items(bad);
    }
}

#[test]
fn reused_overflow_ftl_keys_resolve_in_en_and_zh_cn() {
    let keys = [
        "menu-bookmarks",
        "menu-group",
        "menu-zoom",
        "menu-hdr-checked",
        "menu-hdr-unchecked",
        "menu-image",
        "menu-slideshow",
        "menu-copy-to",
        "menu-pin",
        "hover-open",
        "hover-select",
        "hover-lock",
        "hover-locked",
        "ctx-rotate-cw",
    ];
    for locale in ["en", "zh-CN"] {
        let tr = Translator::new(locale);
        for key in keys {
            let val = tr.t(key);
            assert!(!val.is_empty(), "empty translation for {key} in {locale}");
            assert_ne!(
                val, key,
                "missing translation fallback for {key} in {locale}"
            );
        }
        let pct = tr.t_args("hover-zoom-pct", &[("pct", FluentValue::from("100"))]);
        assert!(
            pct.contains("100"),
            "unexpected hover-zoom-pct in {locale}: {pct}"
        );
    }
}

#[test]
fn overflow_menus_wire_triggers_dismissal_grace_and_hygiene() {
    assert!(MENUBAR_SRC.contains("rv-menu-overflow"));
    assert!(MENUBAR_OVERFLOW_SRC.contains("rv-menu-overflow-menu"));
    assert!(MENUBAR_SRC.contains("UiAction::ToggleMenuOverflow"));
    assert!(MENUBAR_OVERFLOW_SRC.contains("overflow_button_base"));
    assert!(MENUBAR_SRC.contains("\"...\""));
    assert!(MENUBAR_OVERFLOW_SRC.contains("menu_overflow_position"));
    for needle in [
        "TopPanelKind::Bookmarks",
        "TopPanelKind::GroupSort",
        "TopPanelKind::Zoom",
        "UiAction::ToggleHdrPreview",
        "TopPanelKind::Image",
        "TopPanelKind::Slideshow",
        "TopPanelKind::CopyToFolder",
        "Command::ToggleAlwaysOnTop",
    ] {
        assert!(MENUBAR_SRC.contains(needle), "menubar missing {needle}");
    }
    for needle in [
        "P::Bookmarks",
        "P::GroupSort",
        "P::Zoom",
        "UiAction::ToggleHdrPreview",
        "P::Image",
        "P::Slideshow",
        "P::CopyToFolder",
        "Command::ToggleAlwaysOnTop",
    ] {
        assert!(
            MENUBAR_OVERFLOW_SRC.contains(needle),
            "menubar_overflow missing {needle}"
        );
    }

    assert!(HOVER_BAR_SRC.contains("rv-hb-overflow"));
    assert!(HOVER_BAR_SRC.contains("rv-hb-overflow-menu"));
    assert!(HOVER_BAR_SRC.contains("visible_hover_bar_items(params.view_w)"));
    assert!(HOVER_BAR_SRC.contains("UiAction::ToggleHoverBarOverflow"));
    assert!(HOVER_BAR_SRC.contains("overflow_button_base"));
    assert!(HOVER_BAR_SRC.contains("set_hover_bar_hovered"));
    assert!(HOVER_BAR_SRC.contains("\"...\""));
    for needle in [
        "Command::RequestOpenFileDialog",
        "UiModalKind::FileNavigator",
        "Command::ViewZoomTo(z_out)",
        "Command::ViewActualSize",
        "Command::ViewZoomTo(z_in)",
        "Command::ViewFit",
        "Command::RotateCw",
        "Command::NavPrev",
        "Command::NavNext",
        "Command::ToggleLockHoverBar",
    ] {
        assert!(HOVER_BAR_SRC.contains(needle), "hover_bar missing {needle}");
    }

    assert!(CHROME_MOD_SRC.contains("rv-overflow-backdrop"));
    assert!(CHROME_MOD_SRC.contains("UiAction::CloseOverflowMenus"));
    assert!(CHROME_MOD_SRC.contains("render_menu_overflow_menu"));
    assert!(CHROME_MOD_SRC.contains("render_hover_bar_overflow_menu"));
    assert!(CHROME_MOD_SRC.contains("hover_bar::render_hover_bar(snap, ui, params, cx)"));
    assert!(CHROME_MOD_SRC.contains("ui.menu_overflow_open || ui.hover_bar_overflow_open"));
    assert!(SHELL_SRC.contains("Command::CloseOverlays"));
    assert!(SHELL_SRC.contains("close_overflow_menus"));
    assert!(SHELL_ACTIONS_SRC.contains("UiAction::ToggleMenuOverflow"));
    assert!(SHELL_ACTIONS_SRC.contains("UiAction::ToggleHoverBarOverflow"));
    assert!(SHELL_ACTIONS_SRC.contains("UiAction::CloseOverflowMenus"));
    assert!(SHELL_ACTIONS_SRC.contains("spawn_hover_bar_grace"));
    assert!(SHELL_RENDER_SRC.contains("sync_overflow_menus_for_viewport"));
    assert!(UI_ACTIONS_SRC.contains("menu_overflow_open"));
    assert!(UI_ACTIONS_SRC.contains("hover_bar_overflow_open"));

    let prod_sources = [
        ("menubar.rs", MENUBAR_SRC),
        ("menubar_overflow.rs", MENUBAR_OVERFLOW_SRC),
        ("hover_bar.rs", HOVER_BAR_SRC),
        (
            "chrome/mod.rs",
            CHROME_MOD_SRC
                .split("#[cfg(test)]")
                .next()
                .unwrap_or(CHROME_MOD_SRC),
        ),
        (
            "shell.rs",
            SHELL_SRC.split("#[cfg(test)]").next().unwrap_or(SHELL_SRC),
        ),
        (
            "shell_actions.rs",
            SHELL_ACTIONS_SRC
                .split("#[cfg(test)]")
                .next()
                .unwrap_or(SHELL_ACTIONS_SRC),
        ),
        (
            "ui_actions.rs",
            UI_ACTIONS_SRC
                .split("#[cfg(test)]")
                .next()
                .unwrap_or(UI_ACTIONS_SRC),
        ),
    ];
    for (name, src) in prod_sources {
        assert!(!src.contains(".unwrap()"), "{name} contains bare .unwrap()");
        assert!(!src.contains(".expect("), "{name} contains bare .expect(");
        assert!(
            !src.contains("#[allow(clippy::"),
            "{name} contains #[allow(clippy::...)]"
        );
    }
    assert!(MENUBAR_SRC.lines().count() <= 700);
    assert!(MENUBAR_OVERFLOW_SRC.lines().count() < 700);
    assert!(HOVER_BAR_SRC.lines().count() < 750);
    assert!(CHROME_MOD_SRC.lines().count() <= 700);
    assert!(SHELL_SRC.lines().count() <= 700);
    assert!(SHELL_ACTIONS_SRC.lines().count() <= 700);
    assert!(SHELL_RENDER_SRC.lines().count() <= 700);
}

#[test]
fn r1_f1_overflow_menu_z_order_and_slideshow_badge_suppression() {
    let ov_pos = CHROME_MOD_SRC
        .find("menubar::render_menu_overflow_menu(")
        .unwrap_or_else(|| panic!("missing render_menu_overflow_menu call"));
    for lower in [
        "osd_and_status::render_update_notice(",
        "osd_and_status::render_whats_new_banner(",
        "osd_and_status::render_osd_and_toast(",
        "hover_bar::render_scrubber(",
        "hover_bar::render_hover_bar(",
        "hover_bar::render_hover_bar_overflow_menu(",
    ] {
        let lower_pos = CHROME_MOD_SRC
            .find(lower)
            .unwrap_or_else(|| panic!("missing {lower}"));
        assert!(
            ov_pos > lower_pos,
            "render_menu_overflow_menu must render above {lower}"
        );
    }
    let ctx_pos = CHROME_MOD_SRC
        .find("context_menu::render_context_menu(")
        .unwrap_or_else(|| panic!("missing render_context_menu call"));
    assert!(
        ov_pos < ctx_pos,
        "render_menu_overflow_menu must sit right before render_context_menu"
    );
    let guard_window = &CHROME_MOD_SRC[ov_pos.saturating_sub(120)..ov_pos];
    assert!(guard_window.contains("top_visible"));
    assert!(guard_window.contains("!snap.chrome.mini_title"));
    let badge_pos = CHROME_MOD_SRC
        .find("render_slideshow_badge(")
        .unwrap_or_else(|| panic!("missing render_slideshow_badge call"));
    let badge_window = &CHROME_MOD_SRC[badge_pos..CHROME_MOD_SRC.len().min(badge_pos + 160)];
    assert!(
        badge_window.contains("ui.active_top_panel.is_some() || ui.menu_overflow_open"),
        "slideshow badge must hide while menu_overflow_open is true"
    );
}

#[test]
fn r1_f5_menubar_fits_window_min_size_240px_and_hdr_width() {
    for w in [240.0_f32, 279.0, 289.9] {
        let vis = visible_menu_items(w);
        assert!(!vis.zoom, "zoom must fold below 290px (at {w}px)");
        assert!(!vis.pin, "pin must fold below 290px (at {w}px)");
        assert_eq!(hidden_menu_items(w).len(), ALL_MENU_ITEMS.len());
        let est = estimated_menubar_width(w);
        assert_eq!(est, 187.0, "expected folded menubar width at {w}px");
        assert!(est <= w, "menubar width {est} exceeds {w}px");
        let (left, top, width) = menu_overflow_position(w, 180.0, ALL_MENU_ITEMS.len());
        assert!(left >= 0.0 && left + width <= w + 0.01);
        assert!((0.0..=180.0).contains(&top));
    }
    for w in [290.0_f32, 320.0] {
        let vis = visible_menu_items(w);
        assert!(vis.zoom && vis.pin, "zoom+pin stay visible at {w}px");
        assert_eq!(hidden_menu_items(w).len(), 6);
        let est = estimated_menubar_width(w);
        assert_eq!(est, 279.0);
        assert!(est <= w);
    }
    // Reflects MENU_W_HDR bumped from 72.0 to 78.0 while staying comfortably inside 560px.
    assert_eq!(estimated_menubar_width(560.0), 520.0);
    assert!(estimated_menubar_width(560.0) <= 560.0);
}

#[test]
fn f8_and_f9_overflow_menus_dismiss_on_delete_dialog_and_sibling_actions() {
    let shell_delete_src = include_str!("../src/shell_delete.rs");
    let present_start = shell_delete_src
        .find("fn present_delete_dialog(")
        .unwrap_or_else(|| panic!("missing present_delete_dialog"));
    let present_rest = &shell_delete_src[present_start..];
    let present_window = present_rest
        .split("fn execute_delete(")
        .next()
        .unwrap_or(present_rest);
    assert!(
        present_window.contains("close_overflow_menus: true"),
        "present_delete_dialog must request closing overflow menus"
    );
    let finish_start = shell_delete_src
        .find("fn finish_delete_follow_up(")
        .unwrap_or_else(|| panic!("missing finish_delete_follow_up"));
    let finish_rest = &shell_delete_src[finish_start..];
    let finish_window = finish_rest
        .split("pub(super) fn handle_delete_effect(")
        .next()
        .unwrap_or(finish_rest);
    assert!(
        finish_window.contains("if follow_up.close_overflow_menus")
            && finish_window.contains("self.close_overflow_menus(cx)"),
        "finish_delete_follow_up must delegate overflow dismissal to close_overflow_menus(cx)"
    );
    let delete_prod = shell_delete_src
        .split("#[cfg(test)]")
        .next()
        .unwrap_or(shell_delete_src);
    assert!(!delete_prod.contains(".unwrap()"));
    assert!(!delete_prod.contains(".expect("));
    assert!(!delete_prod.contains("#[allow(clippy::"));

    for (marker, action_call) in [
        (
            "UiAction::Dispatch(cmd) => {",
            "self.dispatch_command(cmd, window, cx);",
        ),
        (
            "UiAction::ShowToast(msg) => {",
            "self.show_ui_toast(msg, cx);",
        ),
        (
            "UiAction::OpenMap { lat, lon } => {",
            "open_map_url(lat, lon)",
        ),
    ] {
        let start = SHELL_ACTIONS_SRC
            .find(marker)
            .unwrap_or_else(|| panic!("missing {marker} in shell_actions.rs"));
        let window = &SHELL_ACTIONS_SRC[start..SHELL_ACTIONS_SRC.len().min(start + 260)];
        let close_pos = window
            .find("self.close_overflow_menus(cx)")
            .unwrap_or_else(|| panic!("{marker} must call self.close_overflow_menus(cx)"));
        let act_pos = window
            .find(action_call)
            .unwrap_or_else(|| panic!("{marker} missing {action_call}"));
        assert!(
            close_pos < act_pos,
            "{marker} must close overflow menus before executing {action_call}"
        );
    }

    assert!(SHELL_ACTIONS_SRC.lines().count() <= 700);
    assert!(CHROME_MOD_SRC.lines().count() <= 700);
    assert!(HOVER_BAR_SRC.lines().count() < 750);
}
