// SPDX-License-Identifier: GPL-3.0-only
//! GPUI viewer shell: translates input events into `rv_core::Command`, executes side effects
//! (latest-wins primary/secondary decoding, prefetching, metadata, animation streaming,
//! slideshow, GPU surface presentation), and renders pure `ViewSnapshot` state.

#[path = "shell_render.rs"]
mod shell_render;

#[path = "shell_actions.rs"]
mod shell_actions;
#[path = "shell_archive.rs"]
mod shell_archive;
#[path = "shell_archive_modal.rs"]
mod shell_archive_modal;
#[path = "shell_capture.rs"]
mod shell_capture;
#[path = "shell_daily_ops.rs"]
mod shell_daily_ops;
#[path = "shell_decode_runtime.rs"]
mod shell_decode_runtime;
#[path = "shell_delete.rs"]
mod shell_delete;
#[path = "shell_effects.rs"]
mod shell_effects;
#[path = "shell_file_ops.rs"]
mod shell_file_ops;
#[path = "shell_input.rs"]
mod shell_input;
#[path = "shell_modals.rs"]
mod shell_modals;
#[path = "shell_thumbnails.rs"]
mod shell_thumbnails;
#[path = "shell_update_runtime.rs"]
mod shell_update_runtime;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::time::Instant;

use gpui::{
    Context, Entity, FocusHandle, ImageSource, Task, Window, div, img, prelude::*, px, rgb,
};
use rv_core::{
    Command, Effect, LoadId, LoadState, OverlayState, UpdateNotes, ViewerSession,
    WhatsNewPresentation,
};

use crate::chrome::{
    ChromeFrameParams, NonReadyLayer, classify_non_ready, compose_shell_root,
    handle_hover_bar_hovered, handle_shell_key_down, render_empty_center, spawn_hover_bar_grace,
    update_hover_zones,
};
use crate::dialogs::{FileNavigatorView, MetaInfoModalView, SettingsModalView, UpdateModalView};
use crate::i18n::Translator;
use crate::input::InputRouter;
use crate::modes::slideshow_transition::{LayerRect, SlideshowTransitionController};
use crate::presenter::{GpuiFramePresenter, SurfaceRenderRequest, physical_viewport_size};
use crate::theme::{ThemePalette, is_dark_appearance};
use crate::title::format_window_title_localized;
use crate::ui_actions::{ShellUiState, UiAction, UiModalKind, command_refreshes_osd};

pub use shell_actions::{open_map_url, persist_last_seen_version};
use shell_effects::{
    ActiveAnimation, DecodeTargetSlot, SurfaceRenderKey, decode_slot_for_id, format_has_alpha,
    format_image_error_for_log, open_path_in_session, rotate_180, rv_timing_enabled,
};
pub use shell_effects::{
    ArchiveServicePort, ExternalToolStatus, HostPlatform, MediaPipelinePorts, NeighborPrefetcher,
    NoopHostPlatform, NoopTelemetry, PixelTransformFn, PrefetchedDecode, ShellConfig,
    ShellTelemetry, SurfaceProviderInit, SurfaceProviderPoller, ThumbnailFrame, ThumbnailOutcome,
    ThumbnailProvider, UpdateDownloadEvent, UpdateDownloadHandle, UpdateService, WhatsNewConfig,
    redact_path_for_log,
};
use shell_thumbnails::{PrefetchCacheScope, ThumbnailIdleTracker};
pub use shell_update_runtime::apply_update_check_persistence;

/// Failure surfaced by [`HostPlatform::move_file`] so the shell can choose the matching toast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveFileFailure {
    /// The destination already contains an entry with the same file name.
    TargetExists(PathBuf),
    /// Any other I/O failure rendered in the move-failed toast.
    Failed(String),
}

struct RenderCoordinator {
    presenter: GpuiFramePresenter,
    surface_poller: Option<SurfaceProviderPoller>,
    backend_name: String,
    last_render_key: Option<SurfaceRenderKey>,
    rendered_via_surface: bool,
    last_primary_id: Option<LoadId>,
    last_secondary_id: Option<LoadId>,
    is_interacting: bool,
    settle_generation: u64,
    settle_task: Option<Task<()>>,
    gpu_poll_task: Option<Task<()>>,
    transition: SlideshowTransitionController<Arc<gpui::RenderImage>>,
    last_image_rect: Option<LayerRect>,
    presented_primary_id: Option<LoadId>,
}

impl RenderCoordinator {
    fn new(surface_poller: Option<SurfaceProviderPoller>) -> Self {
        Self {
            presenter: GpuiFramePresenter::default(),
            surface_poller,
            backend_name: "cpu-fallback".to_owned(),
            last_render_key: None,
            rendered_via_surface: false,
            last_primary_id: None,
            last_secondary_id: None,
            is_interacting: false,
            settle_generation: 0,
            settle_task: None,
            gpu_poll_task: None,
            transition: SlideshowTransitionController::new(),
            last_image_rect: None,
            presented_primary_id: None,
        }
    }
}

#[derive(Default)]
struct MediaJobTracker {
    active_primary_decode_task: Option<Task<()>>,
    active_secondary_decode_task: Option<Task<()>>,
    active_primary_metadata_task: Option<Task<()>>,
    active_secondary_metadata_task: Option<Task<()>>,
    active_anim_probe_task: Option<Task<()>>,
    anim_tick_task: Option<Task<()>>,
    slideshow_tick_task: Option<Task<()>>,
    active_animation: Option<ActiveAnimation>,
    paired_scan_generation: u64,
    paired_scan_dirs_key: BTreeSet<PathBuf>,
    prefetched: Option<PrefetchedDecode>,
    prefetch_generation: u64,
    prefetch_scope: PrefetchCacheScope,
    thumbnail_generation: u64,
    thumbnail_poll_generation: u64,
    thumbnail_idle: ThumbnailIdleTracker,
    thumbnail_idle_task: Option<Task<()>>,
}

#[derive(Default)]
struct UpdateCoordinator {
    update_task: Option<Task<()>>,
    initial_update_task: Option<Task<()>>,
    update_download_task: Option<Task<()>>,
    update_cancel: Option<Arc<AtomicBool>>,
    skip_next_exit_auto_apply: bool,
}

#[derive(Default)]
struct PointerInteraction {
    dragging: bool,
    last_pointer: Option<(f32, f32)>,
    pointer_down_pos: Option<(f32, f32)>,
}

/// GPUI root view isolating GPUI 0.3.0 event handling, background task scheduling, and rendering.
pub struct ViewerShell {
    pub(crate) session: ViewerSession,
    pub(crate) input_router: InputRouter,
    media: MediaPipelinePorts,
    pub(crate) telemetry: Rc<dyn ShellTelemetry>,
    version: &'static str,
    host: Arc<dyn HostPlatform>,
    update_service: Option<Arc<dyn UpdateService>>,
    release_notes: Option<UpdateNotes>,
    render: RenderCoordinator,
    media_jobs: MediaJobTracker,
    update: UpdateCoordinator,
    pointer: PointerInteraction,
    file_op_generation: u64,
    pub(super) clipboard_copy_gen: Arc<AtomicU64>,
    file_navigator_modal: Option<Entity<FileNavigatorView>>,
    settings_modal: Option<Entity<SettingsModalView>>,
    meta_info_modal: Option<Entity<MetaInfoModalView>>,
    update_modal: Option<Entity<UpdateModalView>>,
    debug_log: bool,
    pub(crate) os_is_dark: bool,
    pub(crate) translator: Translator,
    on_first_frame: Option<Rc<dyn Fn()>>,
    pub(crate) ui_state: ShellUiState,
    last_title: String,
    osd_generation: u64,
    osd_dismiss_armed: bool,
    osd_dismiss_task: Option<Task<()>>,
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
        let ShellConfig {
            media,
            host,
            update_service,
            telemetry,
            version,
            prefetched,
            app_config,
            bookmarks,
            surface_poller,
            whats_new,
            debug_log,
            on_first_frame,
        } = config;
        session.apply_config(app_config.clone());
        if !bookmarks.is_empty() {
            session.set_bookmarks(bookmarks);
        }
        let input_router = InputRouter::from_config(&app_config);
        let translator = Translator::from_preference(&app_config.language);
        let os_is_dark = is_dark_appearance(window.appearance());
        let WhatsNewConfig {
            presentation: startup_whats_new,
            release_notes,
        } = whats_new;
        let initial_update_rx = update_service
            .as_ref()
            .and_then(|service| service.take_initial_check_rx());
        let mut ui_state = ShellUiState::default();
        if matches!(
            startup_whats_new,
            WhatsNewPresentation::Modal | WhatsNewPresentation::Banner
        ) && let Some(notes) = release_notes
            .as_ref()
            .filter(|notes| notes.version == version)
        {
            ui_state.whats_new_notes = Some(notes.clone());
            match startup_whats_new {
                WhatsNewPresentation::Modal => ui_state.active_modal = UiModalKind::WhatsNew,
                WhatsNewPresentation::Banner => ui_state.whats_new_banner_visible = true,
                WhatsNewPresentation::None => {}
            }
        }

        let prefetch_scope = PrefetchCacheScope::from_snapshot(&session.snapshot());
        let mut shell = Self {
            session,
            input_router,
            media,
            telemetry,
            version,
            host,
            update_service,
            release_notes,
            render: RenderCoordinator::new(surface_poller),
            media_jobs: MediaJobTracker {
                prefetched,
                prefetch_scope,
                ..MediaJobTracker::default()
            },
            update: UpdateCoordinator::default(),
            pointer: PointerInteraction::default(),
            file_op_generation: 0,
            clipboard_copy_gen: Arc::new(AtomicU64::new(0)),
            file_navigator_modal: None,
            settings_modal: None,
            meta_info_modal: None,
            update_modal: None,
            debug_log,
            os_is_dark,
            translator,
            on_first_frame,
            ui_state,
            last_title: String::new(),
            osd_generation: 0,
            osd_dismiss_armed: false,
            osd_dismiss_task: None,
            focus_handle: cx.focus_handle(),
        };

        let _ = shell.poll_surface_provider();
        if shell.render.surface_poller.is_some() {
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
        shell.refresh_paired_candidates(cx);
        shell.ui_state.thumbnail_pool_attached = shell.media.thumbnail_pool.is_some();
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

    pub(super) fn current_release_notes(&self) -> Option<UpdateNotes> {
        self.release_notes
            .as_ref()
            .filter(|notes| notes.version == self.version)
            .cloned()
    }

    fn clear_animation_state(&mut self) {
        self.media_jobs.active_animation = None;
        self.media_jobs.active_anim_probe_task = None;
        self.media_jobs.anim_tick_task = None;
    }

    fn evict_all_cached_ids(&mut self) {
        if let Some(id) = self.render.last_primary_id.take() {
            self.render.presenter.evict_image(id);
        }
        if let Some(id) = self.render.last_secondary_id.take() {
            self.render.presenter.evict_image(id);
        }
    }

    pub(super) fn set_slot_decode_task(&mut self, slot: DecodeTargetSlot, task: Task<()>) {
        match slot {
            DecodeTargetSlot::Primary => {
                self.media_jobs.active_primary_decode_task = Some(task);
            }
            DecodeTargetSlot::Secondary => {
                self.media_jobs.active_secondary_decode_task = Some(task);
            }
        }
    }

    pub(super) fn poll_surface_provider(&mut self) -> bool {
        if self.render.presenter.has_provider() {
            self.render.surface_poller = None;
            return false;
        }
        let Some(poller) = self.render.surface_poller.as_mut() else {
            return false;
        };
        match poller() {
            Some(Ok(init)) => {
                log::info!("GPU backend initialized: {}", init.backend_name);
                self.render.presenter.set_provider(Some(init.provider));
                self.render.backend_name = init.backend_name;
                self.render.last_render_key = None;
                self.render.surface_poller = None;
                true
            }
            Some(Err(err)) => {
                log::warn!("GPU initialization unavailable, using CPU fallback: {err}");
                self.render.surface_poller = None;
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
        let Some(anim) = &mut self.media_jobs.active_animation else {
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
            self.render.presenter.evict_image(active_id);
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
        let prev_files_len = prev_snap.document.files.len();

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
        let is_sort_change = Self::is_sort_command(&cmd);
        let is_grouping_change = matches!(
            cmd,
            Command::SetGroupPairedFiles(_) | Command::SetGroupingPreference(_)
        );
        let is_input_config_change =
            matches!(cmd, Command::SetInputProfile(_) | Command::SetEscAction(_));
        let osd_refresh_command = command_refreshes_osd(&cmd);
        let closes_overflow_menus = matches!(
            cmd,
            Command::CloseOverlays | Command::OpenContextMenu { .. } | Command::ToggleHideChrome
        );
        let effects = self.session.dispatch(cmd);
        if closes_overflow_menus {
            let _ = self.close_overflow_menus(cx);
        }
        self.reconcile_slideshow_transition(&cmd_for_anim, window);
        if is_language_change {
            self.translator = Translator::from_preference(&self.session.config().language);
        }
        if is_input_config_change {
            self.input_router = InputRouter::from_config(self.session.config());
        }
        let target_frame = self.session.snapshot().playback.animation.current_frame;
        let _anim_stepped = self.step_manual_animation_command(&cmd_for_anim, target_frame);
        self.sync_prefetch_cache_scope();
        self.apply_effects_opt(effects, Some(window), cx);
        if is_grouping_change {
            self.invalidate_paired_index(cx);
        } else {
            self.refresh_paired_candidates(cx);
        }
        let (next_files_len, next_current_index) = {
            let snap = self.session.snapshot();
            (snap.document.files.len(), snap.document.current_index)
        };
        let files_len_changed = next_files_len != prev_files_len;
        if files_len_changed {
            let selected = next_current_index.unwrap_or(0);
            self.ui_state.file_nav_selected = selected;
            if let Some(view) = self.file_navigator_modal.as_ref() {
                view.update(cx, |view, child_cx| {
                    view.apply_host_selection(selected, child_cx);
                });
            }
        }
        if (is_sort_change || is_grouping_change || files_len_changed)
            && self.ui_state.active_modal == UiModalKind::FileNavigator
        {
            self.refresh_thumbnail_strip(window, cx);
        }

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

        if osd_refresh_command && self.session.snapshot().osd_hint.is_some() {
            self.refresh_osd_dismiss(cx);
        } else {
            self.sync_osd_dismiss(cx);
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

    pub(super) fn apply_effects_opt(
        &mut self,
        effects: Vec<Effect>,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        for effect in effects {
            match effect {
                Effect::Decode { id, path } => self.handle_decode_effect(id, path, cx),
                Effect::DecodeArchiveMember { id, doc } => self.handle_decode_member(id, doc, cx),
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
                    let host = Arc::clone(&self.host);
                    cx.defer(move |cx| host.spawn_window(opt_path, cx));
                }
                Effect::PrefetchNeighbors(paths) => {
                    if let Some(pool) = &self.media.prefetch_pool {
                        self.media_jobs.prefetch_generation =
                            self.media_jobs.prefetch_generation.wrapping_add(1);
                        pool.cancel_older_than(self.media_jobs.prefetch_generation);
                        pool.request_neighbors(self.media_jobs.prefetch_generation, paths);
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
                    self.host.persist_bookmarks(self.session.bookmarks());
                }
                Effect::ShowOsd(_) => {
                    self.refresh_osd_dismiss(cx);
                    cx.notify();
                }
                Effect::SetAlwaysOnTop(on_top) => {
                    if let Some(win) = window.as_deref_mut() {
                        self.host.set_always_on_top(win, on_top);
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
                    persist_config_for_session(&self.session, self.host.as_ref());
                }
                Effect::DeleteCurrent { path, mode } => {
                    self.handle_delete_effect(path, mode, window.as_deref_mut(), cx);
                }
                Effect::OpenLogsDir => {
                    self.host.open_logs_dir();
                }
                Effect::ExportDiagnostics => self.spawn_export_diagnostics(cx),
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

    fn compose_layers(
        &self,
        base_layer: Option<gpui::AnyElement>,
        snap: &rv_core::ViewSnapshot<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let vp = window.viewport_size();
        let (vw, vh) = (vp.width.as_f32(), vp.height.as_f32());
        let palette = ThemePalette::from_preference(snap.config.theme, self.os_is_dark);
        let params = ChromeFrameParams {
            view_w: if vw > 0.0 { vw } else { 1200.0 },
            view_h: if vh > 0.0 { vh } else { 800.0 },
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
            self.active_modal_views(),
            window,
            cx,
        )
    }
}

/// Persist only the configuration that is safe for disk (temporary CLI profile overrides excluded).
pub fn persist_config_for_session(session: &ViewerSession, host: &dyn HostPlatform) {
    host.persist_config(&session.config_for_persistence());
}
