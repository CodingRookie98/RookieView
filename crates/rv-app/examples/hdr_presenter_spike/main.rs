// SPDX-License-Identifier: GPL-3.0-only
//! Wave 1A minimal real-hardware HDR presenter spike for RookieView v0.5.0.
//!
//! Run on Windows with an HDR-capable display (e.g. XMI300C 4K HDR400) to compare:
//! - Route A (`Underlay`): unowned `WS_POPUP` HWND behind GPUI's `Transparent` main window.
//! - Route B (`Child`): `WS_CHILD` HWND that hides automatically whenever UI overlays are shown.
//!
//! Non-Windows targets compile cleanly as a no-op stub.

#[cfg(windows)]
mod hdr_backend;
#[cfg(windows)]
mod win32_probe;

#[cfg(not(windows))]
fn main() {
    println!("hdr_presenter_spike is Windows-only (requires DX12 + DXGI HDR10/scRGB swapchain).");
}

#[cfg(windows)]
fn main() {
    windows_spike::run();
}

#[cfg(windows)]
mod windows_spike {
    use std::time::{Duration, Instant};

    use gpui::{
        App, Bounds, Context, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent,
        MouseMoveEvent, MouseUpEvent, Render, ScrollDelta, ScrollEvent, Window,
        WindowBackgroundAppearance, WindowBounds, WindowOptions, div, hsla, prelude::*, px, rgb,
        rgba, size,
    };
    use gpui_platform::application;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    use crate::hdr_backend::{HdrOutputMode, PatternViewParams, PresenterRoute, SpikeHdrBackend};

    pub fn run() {
        application().run(|cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1200.0), px(800.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_background: WindowBackgroundAppearance::Transparent,
                    window_min_size: Some(size(px(320.0), px(240.0))),
                    app_id: Some("io.rookieview.HdrSpike".to_owned()),
                    ..Default::default()
                },
                |window, cx| {
                    let view = cx.new(|cx| SpikeView::new(window, cx));
                    let focus = view.read(cx).focus_handle.clone();
                    window.focus(&focus, cx);
                    view
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
    }

    struct SpikeView {
        backend: Option<SpikeHdrBackend>,
        init_error: Option<String>,
        route: PresenterRoute,
        output_mode: HdrOutputMode,
        panel_open: bool,
        hover_bar_pinned: bool,
        hover_bar_zone: bool,
        context_menu_pos: Option<(f32, f32)>,
        pattern_params: PatternViewParams,
        dragging: bool,
        last_pointer: Option<(f32, f32)>,
        drag_events: u64,
        wheel_events: u64,
        last_subclass_seq: u64,
        last_probe_at: Instant,
        focus_handle: FocusHandle,
        hdr_shown: bool,
        fallback_reason: String,
    }

    impl SpikeView {
        fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
            let route = PresenterRoute::Underlay;
            let output_mode = HdrOutputMode::ScRgbLinear;
            let hwnd = extract_win32_hwnd(window);
            let (backend, init_error) = match hwnd {
                Ok(raw_hwnd) => match SpikeHdrBackend::new(raw_hwnd, route, output_mode) {
                    Ok(b) => (Some(b), None),
                    Err(err) => (None, Some(err)),
                },
                Err(err) => (None, Some(err)),
            };
            window.set_background_appearance(background_for_route(route));

            // Poll every 250ms so same-monitor Windows HDR toggles (where GPUI's
            // display_observers may not fire because display_id is unchanged) update <= 500ms.
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(250))
                        .await;
                    let ok = this
                        .update(cx, |view, cx| {
                            let need_probe = view.backend.as_ref().is_some_and(|b| {
                                b.subclass_seq() != view.last_subclass_seq
                                    || view.last_probe_at.elapsed() >= Duration::from_millis(500)
                            });
                            if need_probe {
                                if let Some(b) = view.backend.as_mut() {
                                    view.last_subclass_seq = b.subclass_seq();
                                    let _ = b.refresh_probe();
                                }
                                view.last_probe_at = Instant::now();
                                cx.notify();
                            }
                        })
                        .is_ok();
                    if !ok {
                        break;
                    }
                }
            })
            .detach();

            Self {
                backend,
                init_error,
                route,
                output_mode,
                panel_open: false,
                hover_bar_pinned: false,
                hover_bar_zone: false,
                context_menu_pos: None,
                pattern_params: PatternViewParams::default(),
                dragging: false,
                last_pointer: None,
                drag_events: 0,
                wheel_events: 0,
                last_subclass_seq: 0,
                last_probe_at: Instant::now(),
                focus_handle: cx.focus_handle(),
                hdr_shown: false,
                fallback_reason: "initializing".to_owned(),
            }
        }

        fn overlay_visible(&self) -> bool {
            self.panel_open
                || self.hover_bar_pinned
                || self.hover_bar_zone
                || self.context_menu_pos.is_some()
        }

        fn switch_route(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            let next = self.route.toggle();
            self.route = next;
            window.set_background_appearance(background_for_route(next));
            if let Some(backend) = self.backend.as_mut()
                && let Err(err) = backend.set_route(next)
            {
                self.init_error = Some(err);
            }
            cx.notify();
        }

        fn switch_format(&mut self, cx: &mut Context<Self>) {
            let next = self.output_mode.toggle();
            self.output_mode = next;
            if let Some(backend) = self.backend.as_mut() {
                backend.set_output_mode(next);
            }
            cx.notify();
        }

        fn sync_native_surface(&mut self) {
            let route = self.route;
            let overlay_visible = self.overlay_visible();
            let params = self.pattern_params;
            let Some(backend) = self.backend.as_mut() else {
                self.hdr_shown = false;
                self.fallback_reason = self
                    .init_error
                    .clone()
                    .unwrap_or_else(|| "backend unavailable".to_owned());
                return;
            };
            if backend.subclass_seq() != self.last_subclass_seq {
                self.last_subclass_seq = backend.subclass_seq();
                let _ = backend.refresh_probe();
                self.last_probe_at = Instant::now();
            }
            let blocked_by_route_b_overlay = route == PresenterRoute::Child && overlay_visible;
            let hdr_active = backend.last_probe().is_hdr_active();
            let should_show = hdr_active && !blocked_by_route_b_overlay;
            match backend.sync_and_render(should_show, params) {
                Ok(shown) => {
                    self.hdr_shown = shown;
                    self.fallback_reason = if shown {
                        String::new()
                    } else if !hdr_active {
                        "SDR monitor / Windows HDR disabled".to_owned()
                    } else if blocked_by_route_b_overlay {
                        "Route B auto-hidden while UI overlay is visible".to_owned()
                    } else {
                        "window not visible / minimized".to_owned()
                    };
                }
                Err(err) => {
                    self.hdr_shown = false;
                    self.fallback_reason = err;
                }
            }
        }

        fn on_key_down(
            &mut self,
            event: &KeyDownEvent,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            match event.keystroke.key.as_str() {
                "m" | "tab" => self.switch_route(window, cx),
                "c" | "space" => self.switch_format(cx),
                "p" => {
                    self.panel_open = !self.panel_open;
                    cx.notify();
                }
                "h" => {
                    self.hover_bar_pinned = !self.hover_bar_pinned;
                    cx.notify();
                }
                "k" => {
                    self.context_menu_pos = if self.context_menu_pos.is_some() {
                        None
                    } else {
                        Some((480.0, 260.0))
                    };
                    cx.notify();
                }
                "r" => {
                    self.pattern_params = PatternViewParams::default();
                    cx.notify();
                }
                "escape" => {
                    if self.context_menu_pos.take().is_some() || self.panel_open {
                        self.panel_open = false;
                        cx.notify();
                    }
                }
                "q" => cx.quit(),
                _ => {}
            }
        }

        fn on_mouse_down(
            &mut self,
            event: &MouseDownEvent,
            _: &mut Window,
            cx: &mut Context<Self>,
        ) {
            let x = event.position.x.as_f32();
            let y = event.position.y.as_f32();
            match event.button {
                MouseButton::Left => {
                    self.context_menu_pos = None;
                    self.dragging = true;
                    self.last_pointer = Some((x, y));
                }
                MouseButton::Right => {
                    self.context_menu_pos = Some((x, y));
                    cx.notify();
                }
                _ => {}
            }
        }

        fn on_mouse_up(&mut self, event: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
            if event.button == MouseButton::Left {
                self.dragging = false;
                self.last_pointer = None;
            }
        }

        fn on_mouse_move(
            &mut self,
            event: &MouseMoveEvent,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            let x = event.position.x.as_f32();
            let y = event.position.y.as_f32();
            let vh = window.viewport_size().height.as_f32().max(1.0);
            let in_hover = y >= (vh - 130.0).max(0.0);
            let mut changed = false;
            if in_hover != self.hover_bar_zone {
                self.hover_bar_zone = in_hover;
                changed = true;
            }
            if self.dragging
                && let Some((lx, ly)) = self.last_pointer
            {
                let dx = x - lx;
                let dy = y - ly;
                let scale = window.scale_factor().max(1.0);
                self.pattern_params.pan_x += dx * scale;
                self.pattern_params.pan_y += dy * scale;
                self.drag_events = self.drag_events.saturating_add(1);
                changed = true;
            }
            self.last_pointer = Some((x, y));
            if changed {
                cx.notify();
            }
        }

        fn on_scroll_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
            let delta_y = match event.delta {
                ScrollDelta::Lines(p) => p.y,
                ScrollDelta::Pixels(p) => p.y.as_f32() / 120.0,
            };
            if delta_y.abs() > f32::EPSILON {
                let factor = if delta_y > 0.0 { 1.1 } else { 1.0 / 1.1 };
                self.pattern_params.zoom = (self.pattern_params.zoom * factor).clamp(0.25, 4.0);
                self.wheel_events = self.wheel_events.saturating_add(1);
                cx.notify();
            }
        }

        fn hud_lines(&self) -> Vec<String> {
            let mut lines = vec![
                format!("Route [M/Tab]: {}", self.route.label()),
                format!("Format [C/Space]: {}", self.output_mode.label()),
                if self.hdr_shown {
                    "HDR Output: ACTIVE (native DX12 swapchain)".to_owned()
                } else {
                    format!("HDR Output: FALLBACK SDR ({})", self.fallback_reason)
                },
            ];
            if let Some(backend) = self.backend.as_ref() {
                let p = backend.last_probe();
                lines.push(format!(
                    "Monitor: {}  HMONITOR=0x{:X}",
                    if p.device_name.is_empty() {
                        "unknown"
                    } else {
                        p.device_name.as_str()
                    },
                    p.hmonitor
                ));
                lines.push(format!(
                    "DisplayConfig: supported={} enabled={} wide={} force_off={} bpc={} sdr_white={}",
                    p.hdr_supported,
                    p.hdr_enabled,
                    p.wide_color_enforced,
                    p.force_disabled,
                    p.bits_per_color_dc,
                    fmt_opt_f32(p.sdr_white_nits_dc)
                ));
                lines.push(format!(
                    "wgpu HDR Info: hdr={:?} max={} full={} min={} sdr_white={} bpc={:?}",
                    p.wgpu_hdr,
                    fmt_opt_f32(p.wgpu_max_nits),
                    fmt_opt_f32(p.wgpu_max_full_nits),
                    fmt_opt_f32(p.wgpu_min_nits),
                    fmt_opt_f32(p.wgpu_sdr_white_nits),
                    p.wgpu_bits_per_color
                ));
                lines.push(format!(
                    "Last subclass evt: {} (seq={})",
                    backend.last_subclass_event(),
                    backend.subclass_seq()
                ));
            }
            lines.push(format!(
                "Input test: zoom={:.2}x pan=({:.0},{:.0}) drag_ev={} wheel_ev={}",
                self.pattern_params.zoom,
                self.pattern_params.pan_x,
                self.pattern_params.pan_y,
                self.drag_events,
                self.wheel_events
            ));
            lines.push(
                "Keys: [M] Route | [C] scRGB/PQ | [P] Panel | [H] HoverBar | [K/RMB] Menu | [R] Reset | [Q] Quit"
                    .to_owned(),
            );
            lines
        }
    }

    impl Render for SpikeView {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.sync_native_surface();
            let transparent_canvas = self.route == PresenterRoute::Underlay && self.hdr_shown;
            let mut root = div()
                .id("hdr-spike-root")
                .track_focus(&self.focus_handle)
                .relative()
                .size_full()
                .overflow_hidden()
                .on_key_down(cx.listener(Self::on_key_down))
                .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
                .on_mouse_down(MouseButton::Right, cx.listener(Self::on_mouse_down))
                .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
                .on_mouse_move(cx.listener(Self::on_mouse_move))
                .on_scroll(cx.listener(Self::on_scroll_wheel));

            if transparent_canvas {
                root = root.bg(rgba(0x0000_0000));
            } else {
                root = root.bg(rgb(0x181a1f)).child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .px_5()
                                .py_3()
                                .rounded_lg()
                                .bg(hsla(0.6, 0.08, 0.14, 0.92))
                                .border_1()
                                .border_color(hsla(0.0, 0.0, 1.0, 0.16))
                                .text_color(rgb(0xe5e7eb))
                                .text_sm()
                                .child(format!("SDR Fallback Active: {}", self.fallback_reason)),
                        ),
                );
            }

            // Top-left live HUD card.
            let mut hud = div()
                .absolute()
                .top(px(14.0))
                .left(px(14.0))
                .px_3()
                .py_2()
                .rounded_lg()
                .bg(hsla(0.6, 0.1, 0.08, 0.78))
                .border_1()
                .border_color(hsla(0.0, 0.0, 1.0, 0.18))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .text_xs()
                .text_color(rgb(0xf3f4f6));
            for line in self.hud_lines() {
                hud = hud.child(div().child(line));
            }
            root = root.child(hud);

            // Pattern legend along the right edge (helps verify step brightness on screen).
            root = root.child(
                div()
                    .absolute()
                    .top(px(14.0))
                    .right(px(14.0))
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .bg(hsla(0.6, 0.1, 0.08, 0.72))
                    .border_1()
                    .border_color(hsla(0.0, 0.0, 1.0, 0.14))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .text_xs()
                    .text_color(rgb(0xd1d5db))
                    .child("Band 1: 50% SDR | SDR White")
                    .child("Band 2: 200 | 300 | 400 | 600 nits")
                    .child("Band 3: 0->600 nits 10-bit ramp")
                    .child("Band 4: 0->400 nits RGB ramp"),
            );

            // Mock semi-transparent rounded top-right panel (`P`).
            if self.panel_open {
                root = root.child(
                    div()
                        .absolute()
                        .top(px(116.0))
                        .right(px(14.0))
                        .w(px(280.0))
                        .p_4()
                        .rounded_xl()
                        .bg(hsla(0.6, 0.12, 0.11, 0.80))
                        .border_1()
                        .border_color(hsla(0.0, 0.0, 1.0, 0.22))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .text_sm()
                        .text_color(rgb(0xf9fafb))
                        .child("Mock HDR Settings Panel")
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0xcbd5e1))
                                .child("Tests rounded corners, translucent alpha blending, and crisp text over HDR highlights."),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x93c5fd))
                                .child("Route A: stays composited above HDR. Route B: hides child HWND automatically."),
                        ),
                );
            }

            // Mock bottom hover bar (`H` or cursor within bottom 130px).
            if self.hover_bar_pinned || self.hover_bar_zone {
                root = root.child(
                    div()
                        .absolute()
                        .bottom(px(20.0))
                        .left(px(0.0))
                        .right(px(0.0))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .px_5()
                                .py_2()
                                .rounded_full()
                                .bg(hsla(0.6, 0.12, 0.10, 0.82))
                                .border_1()
                                .border_color(hsla(0.0, 0.0, 1.0, 0.20))
                                .text_xs()
                                .text_color(rgb(0xf8fafc))
                                .child(
                                    "Mock Hover Bar (130px zone)  |  [M] Switch Route  |  [C] Switch scRGB/PQ  |  [P] Toggle Panel",
                                ),
                        ),
                );
            }

            // Mock right-click context menu (`RMB` or `K`).
            if let Some((mx, my)) = self.context_menu_pos {
                root = root.child(
                    div()
                        .absolute()
                        .left(px(mx.max(8.0)))
                        .top(px(my.max(8.0)))
                        .w(px(210.0))
                        .p_2()
                        .rounded_lg()
                        .bg(hsla(0.6, 0.12, 0.12, 0.90))
                        .border_1()
                        .border_color(hsla(0.0, 0.0, 1.0, 0.22))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .text_xs()
                        .text_color(rgb(0xf1f5f9))
                        .child("Mock Context Menu")
                        .child("Toggle Route (M)")
                        .child("Toggle scRGB / PQ (C)")
                        .child("Reset Pan / Zoom (R)"),
                );
            }

            root
        }
    }

    fn background_for_route(route: PresenterRoute) -> WindowBackgroundAppearance {
        match route {
            PresenterRoute::Underlay => WindowBackgroundAppearance::Transparent,
            PresenterRoute::Child => WindowBackgroundAppearance::Opaque,
        }
    }

    fn extract_win32_hwnd(window: &Window) -> Result<isize, String> {
        let handle = HasWindowHandle::window_handle(window)
            .map_err(|e| format!("window_handle() failed: {e}"))?;
        match handle.as_raw() {
            RawWindowHandle::Win32(win32) => Ok(win32.hwnd.get()),
            other => Err(format!("expected Win32 window handle, got {other:?}")),
        }
    }

    fn fmt_opt_f32(value: Option<f32>) -> String {
        value.map_or_else(|| "none".to_owned(), |v| format!("{v:.1}"))
    }
}
