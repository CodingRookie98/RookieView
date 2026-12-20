// SPDX-License-Identifier: GPL-3.0-only
//! GPUI viewer shell: translates input events into `rv_core::Command`, executes side effects
//! (latest-wins primary/secondary decoding, prefetching, metadata, animation streaming,
//! slideshow, GPU surface presentation), and renders pure `ViewSnapshot` state.

#[path = "shell_actions.rs"]
mod shell_actions;
#[path = "shell_delete.rs"]
mod shell_delete;
#[path = "shell_effects.rs"]
mod shell_effects;

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use gpui::{
    Context, ExternalPaths, FocusHandle, ImageSource, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ScrollDelta, ScrollEvent, Task, Window, div, img, prelude::*, px,
    rgb,
};
use rv_core::ports::{AnimationOpener, MetadataExtractor};
use rv_core::{
    Command, Effect, ImageDecoder, LoadId, LoadState, OverlayState, ViewerSession,
    WhatsNewPresentation,
};

use crate::chrome::{
    ChromeFrameParams, NonReadyLayer, classify_non_ready, compose_shell_root,
    handle_hover_bar_hovered, handle_shell_key_down, render_empty_center, spawn_hover_bar_grace,
    update_hover_zones,
};
use crate::i18n::Translator;
use crate::input::InputRouter;
use crate::presenter::{GpuiFramePresenter, SurfaceRenderRequest, physical_viewport_size};
use crate::theme::{ThemePalette, is_dark_appearance};
use crate::title::format_window_title_localized;
use crate::ui_actions::{ShellUiState, UiAction, UiModalKind};

pub use shell_actions::{
    MoveFileError, move_file_without_overwrite, open_directory_in_os, open_map_url,
};
use shell_effects::{
    ActiveAnimation, DecodeTargetSlot, SurfaceRenderKey, decode_slot_for_id, format_has_alpha,
    format_image_error_for_log, open_path_in_session, redact_path_for_log, rotate_180,
    rv_timing_enabled,
};
pub use shell_effects::{
    ApplyUpdateFn, DeleteFileFn, ExitAutoApplyGate, NeighborPrefetcher, NoopTelemetry,
    OpenLogsDirFn, PersistBookmarksFn, PersistConfigFn, PixelTransformFn, PrefetchedDecode,
    RestartAppFn, SetAlwaysOnTopFn, ShellConfig, ShellTelemetry, SpawnWindowFn,
    StartUpdateDownloadFn, SurfaceProviderInit, SurfaceProviderPoller, ToggleMaximizeFn,
    UpdateCheckerFn, UpdateDownloadEvent, UpdateDownloadHandle, attempt_exit_auto_apply,
};

/// GPUI root view isolating GPUI 0.3.0 event handling, background task scheduling, and rendering.
pub struct ViewerShell {
    pub(crate) session: ViewerSession,
    pub(crate) input_router: InputRouter,
    pub(super) decoder: Arc<dyn ImageDecoder>,
    transformer: PixelTransformFn,
    pub(crate) telemetry: Rc<dyn ShellTelemetry>,
    version: &'static str,
    pub(super) presenter: GpuiFramePresenter,
    surface_poller: Option<SurfaceProviderPoller>,
    backend_name: String,
    last_render_key: Option<SurfaceRenderKey>,
    rendered_via_surface: bool,
    last_primary_id: Option<LoadId>,
    last_secondary_id: Option<LoadId>,
    pub(super) is_interacting: bool,
    pub(super) settle_generation: u64,
    pub(super) settle_task: Option<Task<()>>,
    pub(super) gpu_poll_task: Option<Task<()>>,
    prefetched: Option<PrefetchedDecode>,
    prefetch_pool: Option<Arc<dyn NeighborPrefetcher>>,
    prefetch_generation: u64,
    pub(super) metadata_extractor: Option<Arc<dyn MetadataExtractor>>,
    pub(super) animation_opener: Option<Arc<dyn AnimationOpener>>,
    pub(super) active_animation: Option<ActiveAnimation>,
    pub(super) update_checker: Option<UpdateCheckerFn>,
    start_update_download: Option<StartUpdateDownloadFn>,
    apply_update: Option<ApplyUpdateFn>,
    restart_app: Option<RestartAppFn>,
    pub(super) auto_apply_on_exit_allowed: bool,
    pub(super) skip_next_exit_auto_apply: bool,
    pub(super) ready_update: Option<Arc<std::sync::Mutex<Option<rv_core::UpdateInfo>>>>,
    pub(super) exit_auto_apply_gate: Arc<ExitAutoApplyGate>,
    pub(super) update_cancel: Option<Arc<AtomicBool>>,
    pub(super) update_download_task: Option<Task<()>>,
    persist_bookmarks: Option<PersistBookmarksFn>,
    persist_config: Option<PersistConfigFn>,
    pub(super) delete_file: Option<DeleteFileFn>,
    open_logs_dir: Option<OpenLogsDirFn>,
    debug_log: bool,
    pub(crate) os_is_dark: bool,
    pub(crate) translator: Translator,
    spawn_window: Option<SpawnWindowFn>,
    set_always_on_top: Option<SetAlwaysOnTopFn>,
    toggle_maximize: Option<ToggleMaximizeFn>,
    on_first_frame: Option<Rc<dyn Fn()>>,
    pub(crate) ui_state: ShellUiState,
    active_primary_decode_task: Option<Task<()>>,
    active_secondary_decode_task: Option<Task<()>>,
    pub(super) active_primary_metadata_task: Option<Task<()>>,
    pub(super) active_secondary_metadata_task: Option<Task<()>>,
    pub(super) active_anim_probe_task: Option<Task<()>>,
    pub(super) anim_tick_task: Option<Task<()>>,
    pub(super) slideshow_tick_task: Option<Task<()>>,
    pub(super) update_task: Option<Task<()>>,
    pub(super) initial_update_task: Option<Task<()>>,
    last_title: String,
    dragging: bool,
    last_pointer: Option<(f32, f32)>,
    pointer_down_pos: Option<(f32, f32)>,
    focus_handle: FocusHandle,
}

/// Resolve the effective wheel delta, honoring Windows `Shift+wheel` horizontal axis
/// translation when `delta_y == 0.0`.
pub fn effective_wheel_delta(delta_x: f32, delta_y: f32, shift: bool) -> f32 {
    if delta_y != 0.0 {
        delta_y
    } else if shift && delta_x != 0.0 {
        delta_x
    } else {
        0.0
    }
}

impl ViewerShell {
    /// Construct a new [`ViewerShell`] and execute any initial session effects.
    pub fn new(
        config: ShellConfig,
        mut session: ViewerSession,
        initial_effects: Vec<Effect>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        session.apply_config(config.app_config.clone());
        if !config.bookmarks.is_empty() {
            session.set_bookmarks(config.bookmarks);
        }
        let input_router = InputRouter::from_config(&config.app_config);
        let translator = Translator::from_preference(&config.app_config.language);
        let os_is_dark = is_dark_appearance(window.appearance());
        let initial_update_rx = config.initial_update_rx;
        let startup_whats_new = config.startup_whats_new;
        let mut ui_state = ShellUiState::default();
        if matches!(
            startup_whats_new,
            WhatsNewPresentation::Modal | WhatsNewPresentation::Banner
        ) && let Some(notes) = crate::dialogs::embedded_release_notes()
            && notes.version == config.version
        {
            ui_state.whats_new_notes = Some(notes);
            match startup_whats_new {
                WhatsNewPresentation::Modal => ui_state.active_modal = UiModalKind::WhatsNew,
                WhatsNewPresentation::Banner => ui_state.whats_new_banner_visible = true,
                WhatsNewPresentation::None => {}
            }
        }

        let mut shell = Self {
            session,
            input_router,
            decoder: config.decoder,
            transformer: config.transformer,
            telemetry: config.telemetry,
            version: config.version,
            presenter: GpuiFramePresenter::default(),
            surface_poller: config.surface_poller,
            backend_name: "cpu-fallback".to_owned(),
            last_render_key: None,
            rendered_via_surface: false,
            last_primary_id: None,
            last_secondary_id: None,
            is_interacting: false,
            settle_generation: 0,
            settle_task: None,
            gpu_poll_task: None,
            prefetched: config.prefetched,
            prefetch_pool: config.prefetch_pool,
            prefetch_generation: 0,
            metadata_extractor: config.metadata_extractor,
            animation_opener: config.animation_opener,
            active_animation: None,
            update_checker: config.update_checker,
            start_update_download: config.start_update_download,
            apply_update: config.apply_update,
            restart_app: config.restart_app,
            auto_apply_on_exit_allowed: config.auto_apply_on_exit_allowed,
            skip_next_exit_auto_apply: false,
            ready_update: config.ready_update,
            exit_auto_apply_gate: config.exit_auto_apply_gate,
            update_cancel: None,
            update_download_task: None,
            persist_bookmarks: config.persist_bookmarks,
            persist_config: config.persist_config,
            delete_file: config.delete_file,
            open_logs_dir: config.open_logs_dir,
            debug_log: config.debug_log,
            os_is_dark,
            translator,
            spawn_window: config.spawn_window,
            set_always_on_top: config.set_always_on_top,
            toggle_maximize: config.toggle_maximize,
            on_first_frame: config.on_first_frame,
            ui_state,
            active_primary_decode_task: None,
            active_secondary_decode_task: None,
            active_primary_metadata_task: None,
            active_secondary_metadata_task: None,
            active_anim_probe_task: None,
            anim_tick_task: None,
            slideshow_tick_task: None,
            update_task: None,
            initial_update_task: None,
            last_title: String::new(),
            dragging: false,
            last_pointer: None,
            pointer_down_pos: None,
            focus_handle: cx.focus_handle(),
        };

        let _ = shell.poll_surface_provider();
        if shell.surface_poller.is_some() {
            shell.start_gpu_poll_task(cx);
        }
        if let Some(rx) = initial_update_rx {
            shell.start_initial_update_listener(rx, cx);
        }
        cx.observe_window_appearance(window, |view, window, cx| {
            let next_dark = is_dark_appearance(window.appearance());
            if view.os_is_dark != next_dark {
                view.os_is_dark = next_dark;
                cx.notify();
            }
        })
        .detach();
        shell.sync_title_if_changed(window);
        shell.apply_effects_opt(initial_effects, Some(window), cx);
        shell
    }

    /// Borrow the focus handle so the caller can focus the window on launch.
    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Borrow the pure UI interaction state (`hover`, `panels`, `modals`, `toast`).
    pub fn ui_state(&self) -> &ShellUiState {
        &self.ui_state
    }

    /// Mutably borrow the pure UI interaction state.
    pub fn ui_state_mut(&mut self) -> &mut ShellUiState {
        &mut self.ui_state
    }

    /// Handle a semantic [`UiAction`] emitted by `chrome`, `modes`, or `dialogs`.
    pub fn handle_ui_action(
        &mut self,
        action: UiAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.execute_ui_action(action, window, cx);
    }

    pub(crate) fn set_hover_bar_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        let (notify, schedule_grace) =
            handle_hover_bar_hovered(&mut self.ui_state, &self.session.snapshot(), hovered);
        if schedule_grace {
            spawn_hover_bar_grace(self.ui_state.hover_generation, cx);
        }
        if notify {
            cx.notify();
        }
    }

    fn clear_animation_state(&mut self) {
        self.active_animation = None;
        self.active_anim_probe_task = None;
        self.anim_tick_task = None;
    }

    fn evict_all_cached_ids(&mut self) {
        if let Some(id) = self.last_primary_id.take() {
            self.presenter.evict_image(id);
        }
        if let Some(id) = self.last_secondary_id.take() {
            self.presenter.evict_image(id);
        }
    }

    pub(super) fn set_slot_decode_task(&mut self, slot: DecodeTargetSlot, task: Task<()>) {
        match slot {
            DecodeTargetSlot::Primary => self.active_primary_decode_task = Some(task),
            DecodeTargetSlot::Secondary => self.active_secondary_decode_task = Some(task),
        }
    }

    pub(super) fn poll_surface_provider(&mut self) -> bool {
        if self.presenter.has_provider() {
            self.surface_poller = None;
            return false;
        }
        let Some(poller) = self.surface_poller.as_mut() else {
            return false;
        };
        match poller() {
            Some(Ok(init)) => {
                log::info!("GPU backend initialized: {}", init.backend_name);
                self.presenter.set_provider(Some(init.provider));
                self.backend_name = init.backend_name;
                self.last_render_key = None;
                self.surface_poller = None;
                true
            }
            Some(Err(err)) => {
                log::warn!("GPU initialization unavailable, using CPU fallback: {err}");
                self.surface_poller = None;
                false
            }
            None => false,
        }
    }

    fn step_manual_animation_command(&mut self, cmd: &Command, target_frame: usize) -> bool {
        let LoadState::Ready { id, .. } = self.session.snapshot().state else {
            return false;
        };
        let active_id = *id;
        let Some(anim) = &mut self.active_animation else {
            return false;
        };
        if anim.load_id != active_id {
            return false;
        }
        let stepped = match cmd {
            Command::AnimNextFrame => anim.advance_next().is_some(),
            Command::AnimFirstFrame => anim.reset_to_first().is_some(),
            Command::AnimPrevFrame | Command::AnimLastFrame => {
                anim.seek_to_frame(target_frame).is_some()
            }
            _ => false,
        };
        if stepped {
            self.presenter.evict_image(active_id);
        }
        stepped
    }

    pub(crate) fn dispatch_command(
        &mut self,
        cmd: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prev_snap = self.session.snapshot();
        let prev_zoom = prev_snap.viewport.zoom();
        let prev_offset = prev_snap.viewport.offset();

        let is_zoom_intent = matches!(
            cmd,
            Command::ViewFit
                | Command::ViewActualSize
                | Command::SetFitPolicy(_)
                | Command::ViewZoomAt { .. }
                | Command::ViewZoomFine { .. }
                | Command::ViewZoomTo(_)
        );
        let is_interactive_motion = matches!(
            cmd,
            Command::ViewZoomAt { .. }
                | Command::ViewZoomFine { .. }
                | Command::ViewZoomTo(_)
                | Command::ViewPanBy { .. }
        );
        let is_pan_intent = matches!(cmd, Command::ViewPanBy { .. });

        if is_interactive_motion {
            self.begin_interaction_settle(cx);
        }

        let cmd_for_anim = cmd.clone();
        let is_language_change = matches!(cmd, Command::SetLanguage(_));
        let is_input_config_change =
            matches!(cmd, Command::SetInputProfile(_) | Command::SetEscAction(_));
        let effects = self.session.dispatch(cmd);
        if is_language_change {
            self.translator = Translator::from_preference(&self.session.config().language);
        }
        if is_input_config_change {
            self.input_router = InputRouter::from_config(self.session.config());
        }
        let target_frame = self.session.snapshot().animation.current_frame;
        let _anim_stepped = self.step_manual_animation_command(&cmd_for_anim, target_frame);
        self.apply_effects_opt(effects, Some(window), cx);

        let next_snap = self.session.snapshot();
        let next_zoom = next_snap.viewport.zoom();
        let next_offset = next_snap.viewport.offset();

        if is_pan_intent {
            if next_offset != prev_offset {
                self.telemetry.mark_pan(next_offset.0, next_offset.1);
                cx.notify();
            }
        } else {
            if is_zoom_intent
                && (next_zoom - prev_zoom).abs() > 1e-6
                && matches!(next_snap.state, LoadState::Ready { .. })
            {
                self.telemetry.mark_zoom(next_zoom);
            }
            cx.notify();
        }

        self.sync_title_if_changed(window);
    }

    pub(crate) fn dispatch_rotate_180(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prev_transform = self.session.snapshot().transform;
        rotate_180(&mut self.session);
        if self.session.snapshot().transform != prev_transform {
            cx.notify();
        }
        self.sync_title_if_changed(window);
    }

    pub(super) fn open_selected_path(
        &mut self,
        path: PathBuf,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let debug_log = self.debug_log;
        let effects = match open_path_in_session(&mut self.session, path.clone()) {
            Ok(effects) => {
                log::info!("opened path={}", redact_path_for_log(&path, debug_log));
                effects
            }
            Err(err) => {
                log::warn!(
                    "cannot open path={}: {}",
                    redact_path_for_log(&path, debug_log),
                    format_image_error_for_log(&err, debug_log)
                );
                return;
            }
        };
        self.apply_effects_opt(effects, window.as_deref_mut(), cx);
        cx.notify();
        if let Some(win) = window {
            self.sync_title_if_changed(win);
        }
    }

    fn handle_decode_effect(&mut self, id: LoadId, path: PathBuf, cx: &mut Context<Self>) {
        let slot = decode_slot_for_id(&self.session, id);
        match slot {
            DecodeTargetSlot::Primary => {
                self.clear_animation_state();
                if let Some(old_id) = self.last_primary_id.replace(id)
                    && old_id != id
                {
                    self.presenter.evict_image(old_id);
                }
            }
            DecodeTargetSlot::Secondary => {
                if let Some(old_id) = self.last_secondary_id.replace(id)
                    && old_id != id
                {
                    self.presenter.evict_image(old_id);
                }
            }
        }
        self.last_render_key = None;

        if slot == DecodeTargetSlot::Primary
            && let Some(prefetched) = self.prefetched.take()
            && prefetched.id == id
        {
            self.consume_prefetched_decode(slot, id, path, prefetched.receiver, cx);
            return;
        }

        if let Some(pool) = &self.prefetch_pool
            && let Some(cached) = pool.take_if_ready(&path)
        {
            self.finish_decode(slot, id, &path, Ok(cached), 0.0, cx);
            return;
        }

        self.spawn_decode_task(slot, id, path, cx);
    }

    pub(super) fn apply_effects_opt(
        &mut self,
        effects: Vec<Effect>,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        for effect in effects {
            match effect {
                Effect::Decode { id, path } => self.handle_decode_effect(id, path, cx),
                Effect::OpenFileDialog => self.open_file_dialog(cx),
                Effect::ToggleFullscreen => {
                    if let Some(win) = window.as_deref_mut() {
                        win.toggle_fullscreen();
                    }
                }
                Effect::ExitFullscreen => {
                    if let Some(win) = window.as_deref_mut()
                        && win.is_fullscreen()
                    {
                        win.toggle_fullscreen();
                    }
                }
                Effect::ExitApp => {
                    if cx.windows().len() <= 1 {
                        let _ = self.try_auto_apply_on_exit();
                        cx.defer(|cx| cx.quit());
                    } else if let Some(win) = window.as_deref_mut() {
                        win.remove_window();
                    }
                }
                Effect::SpawnWindow(opt_path) => {
                    if let Some(spawner) = self.spawn_window.clone() {
                        cx.defer(move |cx| spawner(opt_path, cx));
                    }
                }
                Effect::PrefetchNeighbors(paths) => {
                    if let Some(pool) = &self.prefetch_pool {
                        self.prefetch_generation = self.prefetch_generation.wrapping_add(1);
                        pool.cancel_older_than(self.prefetch_generation);
                        pool.request_neighbors(self.prefetch_generation, paths);
                    }
                }
                Effect::ExtractMetadata { id, path } => self.spawn_metadata_task(id, path, cx),
                Effect::ScheduleAnimTick { id, delay_ms } => {
                    self.schedule_anim_tick(id, delay_ms, cx)
                }
                Effect::ScheduleSlideshowTick { interval_ms } => {
                    self.schedule_slideshow_tick(interval_ms, cx)
                }
                Effect::FetchUpdateManifest { manual } => self.spawn_update_check(manual, cx),
                Effect::PersistBookmarks => {
                    if let Some(persist) = &self.persist_bookmarks {
                        persist(self.session.bookmarks());
                    }
                }
                Effect::ShowOsd(_) => cx.notify(),
                Effect::SetAlwaysOnTop(on_top) => {
                    if let (Some(cb), Some(win)) = (&self.set_always_on_top, window.as_deref_mut())
                    {
                        cb(win, on_top);
                    }
                    cx.notify();
                }
                Effect::OpenSiblingFolder { next } => {
                    self.open_sibling_folder_in_session(next, window.as_deref_mut(), cx);
                }
                Effect::CopyFileToFolder { src, dest_dir } => {
                    self.copy_file_to_dest_dir(&src, &dest_dir, cx);
                }
                Effect::MoveFileToFolder { src, dest_dir } => {
                    self.move_file_to_dest_dir(&src, &dest_dir, window.as_deref_mut(), cx);
                }
                Effect::PersistConfig => {
                    if let Some(persist) = &self.persist_config {
                        persist(self.session.config());
                    }
                }
                Effect::DeleteCurrent { path, mode } => {
                    self.handle_delete_effect(path, mode, window.as_deref_mut(), cx);
                }
                Effect::OpenLogsDir => {
                    if let Some(open_logs) = &self.open_logs_dir {
                        open_logs();
                    }
                }
                Effect::StartUpdateDownload => self.spawn_update_download(cx),
                Effect::CancelUpdateDownload => self.cancel_update_download(cx),
                Effect::ApplyUpdateAndRestart => self.apply_update_and_restart(cx),
                Effect::RestartApp => self.restart_app_now(cx),
            }
        }
    }

    fn sync_title_if_changed(&mut self, window: &mut Window) {
        let title =
            format_window_title_localized(&self.session.snapshot(), self.version, &self.translator);
        if title != self.last_title {
            window.set_window_title(&title);
            self.last_title = title;
        }
    }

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
        self.dragging = false;
        self.last_pointer = None;
        self.pointer_down_pos = None;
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
            self.session.snapshot().overlay,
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
        self.dragging = true;
        self.last_pointer = Some(pos);
        self.pointer_down_pos = Some(pos);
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
        if !self.dragging || !event.dragging() {
            return;
        }
        let now = (event.position.x.as_f32(), event.position.y.as_f32());
        if let Some((lx, ly)) = self.last_pointer {
            self.last_pointer = Some(now);
            self.dispatch_command(
                Command::ViewPanBy {
                    dx: now.0 - lx,
                    dy: now.1 - ly,
                },
                window,
                cx,
            );
        } else {
            self.last_pointer = Some(now);
        }
    }

    fn on_mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.finish_scrubber_drag(cx) {
            return;
        }
        let down_pos = self.pointer_down_pos.take();
        self.reset_drag();
        if self.is_interacting {
            self.is_interacting = false;
            self.settle_generation = self.settle_generation.wrapping_add(1);
            self.settle_task = None;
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

    fn root_div(&self, canvas_bg: u32, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        div()
            .id("rv-root")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(canvas_bg))
            .track_focus(&self.focus_handle)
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

    fn compose_layers(
        &self,
        base_layer: Option<gpui::AnyElement>,
        snap: &rv_core::ViewSnapshot<'_>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let vp = window.viewport_size();
        let palette = ThemePalette::from_preference(snap.theme, self.os_is_dark);
        let params = ChromeFrameParams {
            view_w: if vp.width.as_f32() > 0.0 {
                vp.width.as_f32()
            } else {
                1200.0
            },
            view_h: if vp.height.as_f32() > 0.0 {
                vp.height.as_f32()
            } else {
                800.0
            },
            is_fullscreen: window.is_fullscreen(),
            is_maximized: window.is_maximized(),
            version: self.version,
            translator: &self.translator,
            palette: &palette,
        };
        compose_shell_root(
            self.root_div(palette.canvas_bg, cx),
            base_layer,
            snap,
            &self.ui_state,
            params,
            cx,
        )
    }
}

impl Render for ViewerShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_title_if_changed(window);
        let _ = self.poll_surface_provider();
        // Fire the startup-first-frame hook on every first render path (empty screen,
        // loading/error, and image-ready) so post-update cleanup/seen marking never depend
        // on an image being loaded.
        if let Some(cb) = self.on_first_frame.take() {
            cb();
        }

        let viewport = window.viewport_size();
        let view_w = if viewport.width.as_f32() > 0.0 {
            viewport.width.as_f32()
        } else {
            1200.0
        };
        let view_h = if viewport.height.as_f32() > 0.0 {
            viewport.height.as_f32()
        } else {
            800.0
        };
        if self.session.snapshot().viewport.viewport_size() != (view_w, view_h) {
            let _ = self.session.dispatch(Command::ViewResize {
                width: view_w,
                height: view_h,
            });
        }

        let palette = ThemePalette::from_preference(self.session.snapshot().theme, self.os_is_dark);
        let empty_text_color = palette.empty_text;
        let canvas_bg = palette.canvas_bg;
        let non_ready =
            classify_non_ready(&self.session.snapshot(), self.version, &self.translator);
        if let Some(action) = non_ready {
            let base = match action {
                NonReadyLayer::Clear(msg) => {
                    self.evict_all_cached_ids();
                    self.clear_animation_state();
                    self.presenter.clear_and_drop(window);
                    self.last_render_key = None;
                    msg.map(|text| render_empty_center(text, empty_text_color))
                }
                NonReadyLayer::LoadingOnly => None,
            };
            let snap = self.session.snapshot();
            return self.compose_layers(base, &snap, window, cx);
        }

        let snap = self.session.snapshot();
        let LoadState::Ready { id, image } = snap.state else {
            return self.compose_layers(None, &snap, window, cx);
        };
        let primary_id = *id;
        let primary_image = Arc::clone(image);
        let secondary = match snap.secondary_state {
            LoadState::Ready {
                id: sid,
                image: simg,
            } => Some((*sid, Arc::clone(simg))),
            _ => {
                if matches!(snap.secondary_state, LoadState::Empty)
                    && let Some(old_sec) = self.last_secondary_id.take()
                {
                    self.presenter.evict_image(old_sec);
                }
                None
            }
        };
        let (disp_w, disp_h) = snap.viewport.display_size();
        let (off_x, off_y) = snap.viewport.offset();
        let zoom = snap.viewport.zoom();
        let transform = snap.transform;
        let reading_mode = snap.reading_mode;
        let filter = snap.resample_filter;

        let (active_primary_image, anim_frame_seq) = if let Some(anim) = &self.active_animation
            && anim.load_id == primary_id
            && let Some(frame_img) = &anim.current_frame
        {
            (Arc::clone(frame_img), anim.frame_seq)
        } else {
            (primary_image, 0)
        };

        let (phys_w, phys_h) = physical_viewport_size(view_w, view_h, window.scale_factor());
        let scale = if view_w > 0.0 {
            phys_w as f32 / view_w
        } else {
            window.scale_factor().max(1.0)
        };
        let phys_zoom = zoom * scale;
        let phys_pan_x = off_x * scale;
        let phys_pan_y = off_y * scale;
        let checkerboard = format_has_alpha(active_primary_image.format);

        let key = SurfaceRenderKey::new(
            primary_id,
            secondary.as_ref().map(|(sid, _)| *sid),
            anim_frame_seq,
            transform,
            reading_mode,
            phys_zoom,
            phys_pan_x,
            phys_pan_y,
            phys_w,
            phys_h,
            filter,
            self.is_interacting,
            checkerboard,
            canvas_bg,
            self.presenter.has_provider(),
        );

        let render_image = if self.last_render_key.as_ref() == Some(&key)
            && let Some(active) = self.presenter.active_image()
        {
            Arc::clone(active)
        } else {
            let render_started = Instant::now();
            let gpu_res = if self.presenter.has_provider() {
                let req = SurfaceRenderRequest {
                    primary_id,
                    primary: &active_primary_image,
                    secondary: secondary.as_ref().map(|(sid, simg)| (*sid, simg.as_ref())),
                    transform,
                    reading_mode,
                    zoom: phys_zoom,
                    pan_x: phys_pan_x,
                    pan_y: phys_pan_y,
                    phys_width: phys_w,
                    phys_height: phys_h,
                    filter,
                    is_interacting: self.is_interacting,
                    checkerboard,
                    canvas_bg,
                };
                match self.presenter.present_surface(&req, window) {
                    Ok(img) => {
                        self.rendered_via_surface = true;
                        Some(Ok(img))
                    }
                    Err(gpu_err) => {
                        log::warn!("GPU render failed, falling back to CPU: {gpu_err}");
                        None
                    }
                }
            } else {
                None
            };
            let result = match gpu_res {
                Some(res) => res,
                None => {
                    self.rendered_via_surface = false;
                    self.presenter.present_fallback(
                        primary_id,
                        &active_primary_image,
                        transform,
                        self.transformer,
                        window,
                    )
                }
            };

            match result {
                Ok(img) => {
                    self.last_render_key = Some(key);
                    if rv_timing_enabled() {
                        let frame_ms = render_started.elapsed().as_secs_f64() * 1000.0;
                        let backend = if self.rendered_via_surface {
                            self.backend_name.as_str()
                        } else {
                            "cpu-fallback"
                        };
                        eprintln!("[rv-render] backend={backend} frame_ms={frame_ms:.3}");
                    }
                    img
                }
                Err(err) => {
                    let msg = self.translator.t_args(
                        "error-decode-image",
                        &[("error", fluent_bundle::FluentValue::from(err.to_string()))],
                    );
                    return self.compose_layers(
                        Some(render_empty_center(msg, empty_text_color)),
                        &snap,
                        window,
                        cx,
                    );
                }
            }
        };

        let source: ImageSource = render_image.into();
        self.telemetry.schedule_first_frame(window);

        let (lx, ly, lw, lh) = if self.rendered_via_surface {
            (0.0, 0.0, view_w, view_h)
        } else {
            (off_x, off_y, disp_w, disp_h)
        };
        let image_layer = div()
            .absolute()
            .left(px(lx))
            .top(px(ly))
            .w(px(lw))
            .h(px(lh))
            .child(img(source).size_full())
            .into_any_element();

        self.compose_layers(Some(image_layer), &snap, window, cx)
    }
}
