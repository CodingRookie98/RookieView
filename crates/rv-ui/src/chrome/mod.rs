// SPDX-License-Identifier: GPL-3.0-only
//! Main window visual chrome (custom titlebar, responsive menubar, 130px hover bottom bar,
//! EXIF overlay, context menu, OSD, error state, and update notice).

mod context_menu;
mod exif_overlay;
mod hover_bar;
mod menubar;
mod osd_and_status;
mod titlebar;

use fluent_bundle::FluentValue;
use gpui::{
    AnyElement, AsyncApp, Context, KeyDownEvent, MouseButton, Stateful, WeakEntity, Window, div,
    prelude::*, px, rgb,
};
use rv_core::{Command, LoadState, OverlayState, ViewSnapshot};

use crate::dialogs::ThumbnailRenderCache;
use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::input::InputAction;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, UiAction, UiModalKind};

pub use context_menu::{chrome_toggle_label, clamp_menu_position};
pub use hover_bar::{
    SCRUBBER_BOTTOM_OFFSET, SCRUBBER_HIT_PADDING, SCRUBBER_SIDE_MARGIN, SCRUBBER_TRACK_HEIGHT,
    scrubber_fill_fraction, scrubber_hit_test, scrubber_index_from_x, scrubber_jump_needed,
};
pub use menubar::{MenuVisibility, visible_menu_items};
pub use osd_and_status::{
    UPDATE_NOTICE_NARROW_WIDTH, UPDATE_NOTICE_TOP_GAP, osd_toast_right_inset,
    top_banner_exif_clearance, update_notice_exif_clearance, update_notice_reserved_height,
    update_notice_visible, whats_new_banner_visible,
};

/// Whether a top-bar dropdown/panel should be rendered (independent of chrome visibility).
pub fn should_render_active_top_panel(ui: &ShellUiState) -> bool {
    ui.active_top_panel.is_some()
}

/// Per-frame layout and window chrome inputs passed to [`render_chrome_layers`].
#[derive(Debug, Clone, Copy)]
pub struct ChromeFrameParams<'a> {
    pub view_w: f32,
    pub view_h: f32,
    pub is_fullscreen: bool,
    pub is_maximized: bool,
    pub version: &'a str,
    pub translator: &'a Translator,
    pub palette: &'a ThemePalette,
}

/// Render the full visual chrome overlay layers around the image viewport.
pub fn render_chrome_layers(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    params: ChromeFrameParams<'_>,
    cx: &mut Context<ViewerShell>,
) -> Vec<AnyElement> {
    let mut layers = Vec::new();
    let top_visible = ui.is_top_bar_visible(snap, params.is_fullscreen);
    let tr = params.translator;
    let palette = params.palette;

    if let Some(err_layer) = osd_and_status::render_error_state(snap, tr, palette) {
        layers.push(err_layer);
    }
    if let Some(exif_layer) = exif_overlay::render_exif_overlay(snap, ui, params, cx) {
        layers.push(exif_layer);
    }
    if top_visible {
        layers.push(titlebar::render_titlebar(snap, params, cx));
        if !snap.mini_title {
            layers.push(menubar::render_menubar(snap, ui, params, cx));
        }
    }
    if let Some(panel_layer) = menubar::render_active_top_panel(snap, ui, tr, palette, cx) {
        layers.push(panel_layer);
    }
    if let Some(update_layer) =
        osd_and_status::render_update_notice(snap, top_visible, tr, palette, cx)
    {
        layers.push(update_layer);
    }
    if let Some(banner_layer) = osd_and_status::render_whats_new_banner(
        snap,
        ui,
        top_visible,
        params.view_w,
        tr,
        palette,
        cx,
    ) {
        layers.push(banner_layer);
    }
    if let Some(osd_layer) = osd_and_status::render_osd_and_toast(
        snap,
        ui,
        top_visible,
        params.view_w,
        ui.active_top_panel.is_some(),
        tr,
        palette,
    ) {
        layers.push(osd_layer);
    }
    if ui.is_bottom_bar_visible(snap, params.is_fullscreen) {
        if let Some(scrubber_layer) = hover_bar::render_scrubber(snap, params.view_w, palette) {
            layers.push(scrubber_layer);
        }
        layers.push(hover_bar::render_hover_bar(snap, tr, palette, cx));
    }
    if let Some(menu_layer) = context_menu::render_context_menu(snap, ui, params, cx) {
        layers.push(menu_layer);
    }

    layers
}

pub(super) fn top_chrome_height(snap: &ViewSnapshot<'_>, top_visible: bool) -> f32 {
    if !top_visible {
        0.0
    } else if snap.mini_title {
        titlebar::MINI_TITLEBAR_HEIGHT
    } else {
        titlebar::TITLEBAR_HEIGHT + menubar::MENUBAR_HEIGHT
    }
}

pub(crate) fn action_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<gpui::SharedString>,
    active: bool,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> Stateful<gpui::Div> {
    let bg = if active {
        palette.btn_active_bg
    } else {
        palette.btn_bg
    };
    let hover_bg = if active {
        palette.btn_active_hover
    } else {
        palette.btn_hover
    };
    let text_color = if active {
        palette.btn_active_text
    } else {
        palette.btn_text
    };
    div()
        .id(id)
        .px_2()
        .py(px(3.0))
        .rounded_sm()
        .bg(rgb(bg))
        .text_xs()
        .text_color(rgb(text_color))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(hover_bg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(label.into())
}

/// Icon-only counterpart of [`action_button`] sharing its hot-area and palette states.
pub(crate) fn icon_action_button(
    id: impl Into<gpui::ElementId>,
    glyph: UiIcon,
    glyph_px: f32,
    active: bool,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> Stateful<gpui::Div> {
    let bg = if active {
        palette.btn_active_bg
    } else {
        palette.btn_bg
    };
    let hover_bg = if active {
        palette.btn_active_hover
    } else {
        palette.btn_hover
    };
    let text_color = if active {
        palette.btn_active_text
    } else {
        palette.btn_text
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .px_2()
        .py(px(3.0))
        .rounded_sm()
        .bg(rgb(bg))
        .text_color(rgb(text_color))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(hover_bg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(icon(glyph, glyph_px, text_color))
}

/// Update bottom/top hover zones and return `(should_notify, should_schedule_grace)`.
pub(crate) fn update_hover_zones(
    ui: &mut ShellUiState,
    snap: &ViewSnapshot<'_>,
    y: f32,
    view_h: f32,
    is_fullscreen: bool,
) -> (bool, bool) {
    let was_top = ui.is_top_bar_visible(snap, is_fullscreen);
    let was_bottom = ui.is_bottom_bar_visible(snap, is_fullscreen);
    let prev_bottom_zone = ui.bottom_zone_hovered;

    let in_bottom_zone = y >= (view_h - 130.0).max(0.0);
    let in_top_zone = is_fullscreen && y <= 100.0;
    ui.bottom_zone_hovered = in_bottom_zone;
    ui.top_zone_hovered = in_top_zone;

    let mut schedule_grace = false;
    if in_bottom_zone {
        ui.hover_generation = ui.hover_generation.wrapping_add(1);
        ui.hover_bar_grace_active = false;
    } else if prev_bottom_zone && !ui.hover_bar_hovered {
        ui.hover_bar_grace_active = true;
        ui.hover_generation = ui.hover_generation.wrapping_add(1);
        schedule_grace = true;
    }

    let now_top = ui.is_top_bar_visible(snap, is_fullscreen);
    let now_bottom = ui.is_bottom_bar_visible(snap, is_fullscreen);
    (
        now_top != was_top || now_bottom != was_bottom,
        schedule_grace,
    )
}

/// Update direct hover state of the bottom hover bar and return `(should_notify, should_schedule_grace)`.
pub(crate) fn handle_hover_bar_hovered(
    ui: &mut ShellUiState,
    snap: &ViewSnapshot<'_>,
    hovered: bool,
) -> (bool, bool) {
    let was_visible = ui.is_bottom_bar_visible(snap, false);
    ui.hover_bar_hovered = hovered;
    let mut schedule_grace = false;
    if hovered {
        ui.hover_generation = ui.hover_generation.wrapping_add(1);
        ui.hover_bar_grace_active = false;
    } else if !ui.bottom_zone_hovered {
        ui.hover_bar_grace_active = true;
        ui.hover_generation = ui.hover_generation.wrapping_add(1);
        schedule_grace = true;
    }
    let now_visible = ui.is_bottom_bar_visible(snap, false);
    (now_visible != was_visible, schedule_grace)
}

/// Key disposition when a modal dialog, context menu, or top panel is open.
pub(crate) enum ModalKeyResult {
    NotConsumed,
    Consumed,
    Action(UiAction),
    CloseOverlaysAndPanel,
}

pub(crate) fn route_modal_or_overlay_key(
    ui: &ShellUiState,
    overlay: OverlayState,
    key: &str,
    no_mods: bool,
) -> ModalKeyResult {
    if ui.active_modal != UiModalKind::None {
        if no_mods && key.eq_ignore_ascii_case("escape") {
            return ModalKeyResult::Action(UiAction::CloseModal);
        }
        if ui.active_modal == UiModalKind::DeleteConfirm
            && no_mods
            && (key.eq_ignore_ascii_case("enter") || key.eq_ignore_ascii_case("space"))
        {
            // The default focused button is Cancel; Enter/Space must never confirm deletion.
            return ModalKeyResult::Action(UiAction::CloseModal);
        }
        if ui.active_modal == UiModalKind::FileNavigator && no_mods {
            if key.eq_ignore_ascii_case("enter") {
                return ModalKeyResult::Action(UiAction::ConfirmFileNavJump);
            }
            if key.eq_ignore_ascii_case("up") {
                return ModalKeyResult::Action(UiAction::SelectFileNavIndex(
                    ui.file_nav_selected.saturating_sub(1),
                ));
            }
            if key.eq_ignore_ascii_case("down") {
                return ModalKeyResult::Action(UiAction::SelectFileNavIndex(
                    ui.file_nav_selected.saturating_add(1),
                ));
            }
        }
        return ModalKeyResult::Consumed;
    }

    let has_context_menu = matches!(overlay, OverlayState::ContextMenu { .. });
    if no_mods
        && key.eq_ignore_ascii_case("escape")
        && (has_context_menu || ui.active_top_panel.is_some())
    {
        return ModalKeyResult::CloseOverlaysAndPanel;
    }

    ModalKeyResult::NotConsumed
}

/// Non-ready presentation branch for [`ViewerShell::render`].
pub(crate) enum NonReadyLayer {
    Clear(Option<String>),
    LoadingOnly,
}

pub(crate) fn classify_non_ready(
    snap: &ViewSnapshot<'_>,
    version: &str,
    tr: &Translator,
) -> Option<NonReadyLayer> {
    if snap.startup_error.is_some() {
        return Some(NonReadyLayer::Clear(None));
    }
    match snap.state {
        LoadState::Empty => {
            let msg = if snap.has_list {
                tr.t("empty-no-supported-images")
            } else {
                tr.t_args(
                    "empty-open-prompt",
                    &[("version", FluentValue::from(version))],
                )
            };
            Some(NonReadyLayer::Clear(Some(msg)))
        }
        LoadState::Loading(_) => Some(NonReadyLayer::LoadingOnly),
        LoadState::Failed { .. } => Some(NonReadyLayer::Clear(None)),
        LoadState::Ready { .. } => None,
    }
}

pub(crate) fn render_empty_center(message: String, text_color: u32) -> AnyElement {
    div()
        .absolute()
        .inset_0()
        .px_4()
        .flex()
        .justify_center()
        .items_center()
        .child(
            div()
                .w_full()
                .max_w_full()
                .min_w_0()
                .text_center()
                .text_color(rgb(text_color))
                .child(message),
        )
        .into_any_element()
}

#[expect(
    clippy::too_many_arguments,
    reason = "shell root forwards layers, snapshot, ui state, chrome params, thumbnail cache, window, and context"
)]
pub(crate) fn compose_shell_root(
    mut root: Stateful<gpui::Div>,
    base_layer: Option<AnyElement>,
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    params: ChromeFrameParams<'_>,
    cache: &mut ThumbnailRenderCache,
    window: &mut Window,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let palette = params.palette;
    if let Some(base) = base_layer {
        root = root.child(base);
    }
    for layer in render_chrome_layers(snap, ui, params, cx) {
        root = root.child(layer);
    }
    if let Some(anim_bar) = crate::modes::render_animation_bar(snap, palette, cx) {
        root = root.child(anim_bar);
    }
    if let Some(badge) = crate::modes::render_slideshow_badge(snap, params.translator) {
        root = root.child(badge);
    }
    if let Some(modal) = crate::dialogs::render_active_modal(
        snap,
        ui,
        params.version,
        params.view_w,
        params.view_h,
        params.translator,
        palette,
        cache,
        window,
        cx,
    ) {
        root = root.child(modal);
    }
    root.into_any_element()
}

pub(crate) fn spawn_hover_bar_grace(generation: u64, cx: &mut Context<ViewerShell>) {
    cx.spawn(
        async move |this: WeakEntity<ViewerShell>, cx: &mut AsyncApp| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(150))
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.ui_state.hover_generation == generation
                    && view.ui_state.hover_bar_grace_active
                {
                    view.ui_state.hover_bar_grace_active = false;
                    if !view
                        .ui_state
                        .is_bottom_bar_visible(&view.session.snapshot(), false)
                    {
                        cx.notify();
                    }
                }
            });
        },
    )
    .detach();
}

pub(crate) fn handle_shell_key_down(
    shell: &mut ViewerShell,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut Context<ViewerShell>,
) {
    shell
        .telemetry
        .mark(&format!("key_down key={}", event.keystroke.key));
    if event.keystroke.modifiers.platform || event.keystroke.modifiers.function {
        return;
    }
    let key = event.keystroke.key.as_str();
    let (ctrl, alt, shift) = (
        event.keystroke.modifiers.control,
        event.keystroke.modifiers.alt,
        event.keystroke.modifiers.shift,
    );
    let overlay = shell.session.snapshot().overlay;
    match route_modal_or_overlay_key(&shell.ui_state, overlay, key, !ctrl && !alt && !shift) {
        ModalKeyResult::NotConsumed => {}
        ModalKeyResult::Consumed => return,
        ModalKeyResult::Action(act) => return shell.handle_ui_action(act, window, cx),
        ModalKeyResult::CloseOverlaysAndPanel => {
            if matches!(overlay, OverlayState::ContextMenu { .. }) {
                shell.dispatch_command(Command::CloseOverlays, window, cx);
            }
            if shell.ui_state.active_top_panel.is_some() {
                shell.handle_ui_action(UiAction::CloseTopPanel, window, cx);
            }
            return;
        }
    }
    if let Some(ui_action) = shell.input_router.map_ui_action(key, ctrl, alt, shift) {
        return shell.handle_ui_action(ui_action, window, cx);
    }
    if let Some(action) = shell
        .input_router
        .map_key(key, ctrl, alt, shift, window.is_fullscreen())
    {
        let current_mode = shell.session.snapshot().reading_mode;
        match action.resolve_for_mode(current_mode) {
            InputAction::Single(cmd) => shell.dispatch_command(cmd, window, cx),
            InputAction::Rotate180 => shell.dispatch_rotate_180(window, cx),
            InputAction::SetDualReadingMode { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ModalKeyResult, route_modal_or_overlay_key};
    use crate::ui_actions::{ShellUiState, UiAction, UiModalKind};
    use rv_core::OverlayState;

    #[test]
    fn delete_confirm_modal_consumes_delete_enter_space_and_routes_escape_cancel() {
        let ui = ShellUiState {
            active_modal: UiModalKind::DeleteConfirm,
            ..ShellUiState::default()
        };
        assert!(matches!(
            route_modal_or_overlay_key(&ui, OverlayState::None, "escape", true),
            ModalKeyResult::Action(UiAction::CloseModal)
        ));
        for key in ["enter", "space"] {
            assert!(
                matches!(
                    route_modal_or_overlay_key(&ui, OverlayState::None, key, true),
                    ModalKeyResult::Action(UiAction::CloseModal)
                ),
                "plain key {key} must activate the default Cancel button"
            );
        }
        for key in ["delete", "backspace"] {
            assert!(
                matches!(
                    route_modal_or_overlay_key(&ui, OverlayState::None, key, true),
                    ModalKeyResult::Consumed
                ),
                "plain key {key} must not trigger deletion"
            );
            assert!(
                matches!(
                    route_modal_or_overlay_key(&ui, OverlayState::None, key, false),
                    ModalKeyResult::Consumed
                ),
                "modified key {key} must stay consumed while the dialog is open"
            );
        }
    }

    #[test]
    fn every_modal_kind_blocks_delete_shortcut_keys_until_closed() {
        for modal in [
            UiModalKind::FileNavigator,
            UiModalKind::About,
            UiModalKind::Settings,
            UiModalKind::Update,
            UiModalKind::WhatsNew,
            UiModalKind::DeleteConfirm,
            UiModalKind::MetaInformation,
        ] {
            let ui = ShellUiState {
                active_modal: modal,
                ..ShellUiState::default()
            };
            assert!(
                matches!(
                    route_modal_or_overlay_key(&ui, OverlayState::None, "delete", true),
                    ModalKeyResult::Consumed
                ),
                "{modal:?} must consume Delete"
            );
            assert!(
                matches!(
                    route_modal_or_overlay_key(&ui, OverlayState::None, "delete", false),
                    ModalKeyResult::Consumed
                ),
                "{modal:?} must consume Shift+Delete"
            );
        }
    }

    #[test]
    fn meta_information_modal_closes_on_escape_and_consumes_delete_keys() {
        let ui = ShellUiState {
            active_modal: UiModalKind::MetaInformation,
            ..ShellUiState::default()
        };
        assert!(matches!(
            route_modal_or_overlay_key(&ui, OverlayState::None, "escape", true),
            ModalKeyResult::Action(UiAction::CloseModal)
        ));
        assert!(matches!(
            route_modal_or_overlay_key(&ui, OverlayState::None, "escape", false),
            ModalKeyResult::Consumed
        ));
        assert!(matches!(
            route_modal_or_overlay_key(&ui, OverlayState::None, "delete", true),
            ModalKeyResult::Consumed
        ));
    }
}
