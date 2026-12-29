// SPDX-License-Identifier: GPL-3.0-only
//! Root input/event handlers for [`ViewerShell`] extracted from shell.rs.

use super::*;
use gpui::{
    ExternalPaths, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ScrollDelta, ScrollEvent, div, prelude::*,
};

impl ViewerShell {
    fn on_wheel(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let notches = match event.delta {
            ScrollDelta::Lines(delta) => {
                effective_wheel_delta(delta.x, delta.y, event.modifiers.shift)
            }
            ScrollDelta::Pixels(delta) => {
                effective_wheel_delta(delta.x.as_f32(), delta.y.as_f32(), event.modifiers.shift)
                    / 40.0
            }
        };
        let cursor_x = event.position.x.as_f32();
        let cursor_y = event.position.y.as_f32();
        if let Some(cmd) = self.input_router.map_wheel(
            notches,
            event.modifiers.control,
            event.modifiers.shift,
            cursor_x,
            cursor_y,
        ) {
            self.dispatch_command(cmd, window, cx);
        }
    }

    pub(super) fn reset_drag(&mut self) {
        self.pointer.dragging = false;
        self.pointer.last_pointer = None;
        self.pointer.pointer_down_pos = None;
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.telemetry.mark(&format!(
            "mouse_down button={:?} click_count={} pos={},{}",
            event.button,
            event.click_count,
            event.position.x.as_f32(),
            event.position.y.as_f32()
        ));
        if event.button != MouseButton::Left {
            return;
        }
        window.focus(&self.focus_handle, cx);
        let has_menu = matches!(
            self.session.snapshot().chrome.overlay,
            OverlayState::ContextMenu { .. }
        );
        let has_panel = self.ui_state.active_top_panel.is_some();
        if has_menu || has_panel {
            if has_menu {
                self.dispatch_command(Command::CloseOverlays, window, cx);
            }
            if has_panel {
                self.execute_ui_action(UiAction::CloseTopPanel, window, cx);
            }
            self.reset_drag();
            return;
        }
        if self.try_begin_scrubber_drag(event, window, cx) {
            return;
        }
        if event.click_count == 2 {
            self.reset_drag();
            if window.is_fullscreen() {
                self.dispatch_command(Command::ExitFullscreen, window, cx);
            } else {
                self.execute_ui_action(UiAction::ToggleWindowMaximize, window, cx);
            }
            return;
        }
        let pos = (event.position.x.as_f32(), event.position.y.as_f32());
        self.pointer.dragging = true;
        self.pointer.last_pointer = Some(pos);
        self.pointer.pointer_down_pos = Some(pos);
    }

    fn on_right_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        if self.ui_state.active_top_panel.is_some() {
            self.execute_ui_action(UiAction::CloseTopPanel, window, cx);
        }
        if event.click_count <= 1 {
            let (x, y) = (event.position.x.as_f32(), event.position.y.as_f32());
            self.dispatch_command(Command::OpenContextMenu { x, y }, window, cx);
        }
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let vh = window.viewport_size().height.as_f32();
        let view_h = if vh > 0.0 { vh } else { 800.0 };
        let (notify, schedule_grace) = update_hover_zones(
            &mut self.ui_state,
            &self.session.snapshot(),
            event.position.y.as_f32(),
            view_h,
            window.is_fullscreen(),
        );
        if schedule_grace {
            spawn_hover_bar_grace(self.ui_state.hover_generation, cx);
        }
        if notify {
            cx.notify();
        }
        if self.update_scrubber_drag(event, window, cx) {
            return;
        }
        if !self.pointer.dragging || !event.dragging() {
            return;
        }
        let now = (event.position.x.as_f32(), event.position.y.as_f32());
        if let Some((lx, ly)) = self.pointer.last_pointer {
            self.pointer.last_pointer = Some(now);
            self.dispatch_command(
                Command::ViewPanBy {
                    dx: now.0 - lx,
                    dy: now.1 - ly,
                },
                window,
                cx,
            );
        } else {
            self.pointer.last_pointer = Some(now);
        }
    }

    fn on_mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.finish_scrubber_drag(cx) {
            return;
        }
        let down_pos = self.pointer.pointer_down_pos.take();
        self.reset_drag();
        if self.render.is_interacting {
            self.render.is_interacting = false;
            self.render.settle_generation = self.render.settle_generation.wrapping_add(1);
            self.render.settle_task = None;
            cx.notify();
        }
        if event.button == MouseButton::Left
            && let Some((dx, dy)) = down_pos
            && dx <= 48.0
            && (event.position.x.as_f32() - dx).hypot(event.position.y.as_f32() - dy) < 5.0
        {
            self.dispatch_command(Command::NavPrev, window, cx);
        }
    }

    fn on_drop_paths(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dropped = paths.paths();
        if dropped.len() == 1 {
            self.open_selected_path(dropped[0].clone(), Some(window), cx);
        } else if dropped.len() > 1 {
            self.dispatch_command(Command::OpenPaths(dropped.to_vec()), window, cx);
        }
    }

    pub(super) fn root_div(
        &self,
        canvas_bg: u32,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let mut root = div().id("rv-root").relative().size_full().overflow_hidden();
        if self.render.presenter.active_hdr_pipeline() == rv_core::ActiveHdrPipeline::SdrSrgb {
            root = root.bg(rgb(canvas_bg));
        }
        root.track_focus(&self.focus_handle)
            .on_scroll(cx.listener(Self::on_wheel))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    this.dispatch_command(Command::ToggleFullscreen, window, cx);
                }),
            )
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_right_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                handle_shell_key_down(this, event, window, cx);
            }))
            .on_drop::<ExternalPaths>(cx.listener(Self::on_drop_paths))
    }
}
