// SPDX-License-Identifier: GPL-3.0-only
//! Helper types, telemetry/port definitions, animation stream stepping, and session utilities
//! extracted from `shell.rs` to keep the GPUI view module focused and concise.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use gpui::{AsyncApp, Context, PathPromptOptions, WeakEntity};
use rv_core::{
    Command, DecodedImage, DocumentList, Effect, FormatKind, ImageError, LoadId, LoadState,
    UpdateCheckOutcome, UpdateDownloadProgress, UpdateInfo, UpdateState, ViewerSession,
};

use super::ViewerShell;
use crate::error_format::{format_diagnostics_export_error_toast, format_diagnostics_export_toast};

mod shell_effects_types;
pub(crate) use shell_effects_types::{ActiveAnimation, SurfaceRenderKey};
pub use shell_effects_types::{
    HostPlatform, MediaPipelinePorts, NeighborPrefetcher, NoopHostPlatform, NoopTelemetry,
    PixelTransformFn, PrefetchedDecode, ShellConfig, ShellTelemetry, SurfaceProviderInit,
    SurfaceProviderPoller, ThumbnailFrame, ThumbnailOutcome, ThumbnailProvider,
    UpdateDownloadEvent, UpdateDownloadHandle, UpdateService, WhatsNewConfig,
};

#[cfg(test)]
#[path = "shell_effects_tests.rs"]
mod tests;

pub(crate) fn rv_timing_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED
        .get_or_init(|| std::env::var_os("RV_TIMING").is_some_and(|v| !v.is_empty() && v != "0"))
}

pub(crate) fn rotate_180(session: &mut ViewerSession) {
    let _ = session.dispatch(Command::RotateCw);
    let _ = session.dispatch(Command::RotateCw);
}

pub(crate) fn open_path_in_session(
    session: &mut ViewerSession,
    path: PathBuf,
) -> Result<Vec<Effect>, ImageError> {
    if path.is_dir() {
        let list = DocumentList::from_dir(&path)?;
        Ok(session.with_open_list(list))
    } else {
        let effects = match DocumentList::from_file(&path) {
            Ok(list) => session.with_open_list(list),
            Err(_) => session.dispatch(Command::OpenPath(path)),
        };
        Ok(effects)
    }
}

pub(crate) fn format_has_alpha(format: FormatKind) -> bool {
    matches!(
        format,
        FormatKind::Png
            | FormatKind::Webp
            | FormatKind::Gif
            | FormatKind::Tiff
            | FormatKind::Ico
            | FormatKind::Tga
            | FormatKind::Exr
            | FormatKind::Dds
            | FormatKind::Jxl
            | FormatKind::Psd
            | FormatKind::Svg
            | FormatKind::Jp2
            | FormatKind::Avif
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DecodeTargetSlot {
    Primary,
    Secondary,
}

/// Determine whether an [`Effect::Decode`] targets the primary or secondary dual-page slot.
pub(crate) fn decode_slot_for_id(session: &ViewerSession, id: LoadId) -> DecodeTargetSlot {
    let snap = session.snapshot();
    if matches!(snap.secondary_state, LoadState::Loading(sec_id) if *sec_id == id) {
        DecodeTargetSlot::Secondary
    } else {
        DecodeTargetSlot::Primary
    }
}

pub fn redact_path_for_log(path: &Path, debug_log: bool) -> String {
    if debug_log {
        return path.to_string_lossy().into_owned();
    }
    match path.extension() {
        Some(ext) if !ext.is_empty() => format!("<redacted>.{}", ext.to_string_lossy()),
        _ => "<redacted>".to_owned(),
    }
}

pub(crate) fn format_image_error_for_log(err: &ImageError, debug_log: bool) -> String {
    if debug_log {
        return err.to_string();
    }
    match err {
        ImageError::Io(io_err) => format!("io error ({:?})", io_err.kind()),
        ImageError::Unsupported(_) => "unsupported image format".to_owned(),
        ImageError::Decode(msg) => format!("decode error: {msg}"),
        ImageError::TooLarge(msg) => format!("image too large: {msg}"),
        ImageError::Cancelled => "decode cancelled".to_owned(),
    }
}

impl ViewerShell {
    pub(super) fn start_gpu_poll_task(&mut self, cx: &mut Context<Self>) {
        self.render.gpu_poll_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                for _ in 0..200 {
                    cx.background_executor()
                        .timer(Duration::from_millis(50))
                        .await;
                    let done = this
                        .update(cx, |view, cx| {
                            if view.poll_surface_provider() {
                                cx.notify();
                                true
                            } else {
                                view.render.surface_poller.is_none()
                            }
                        })
                        .unwrap_or(true);
                    if done {
                        return;
                    }
                }
            },
        ));
    }

    pub(super) fn start_initial_update_listener(
        &mut self,
        rx: Receiver<UpdateCheckOutcome>,
        cx: &mut Context<Self>,
    ) {
        self.update.initial_update_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let state = cx
                    .background_executor()
                    .spawn(async move { rx.recv().ok() })
                    .await;
                if let Some(outcome) = state {
                    let _ = this.update(cx, |view, cx| {
                        view.handle_update_check_result(outcome, cx);
                    });
                }
            },
        ));
    }

    pub(super) fn begin_interaction_settle(&mut self, cx: &mut Context<Self>) {
        self.render.is_interacting = true;
        self.render.settle_generation = self.render.settle_generation.wrapping_add(1);
        let generation = self.render.settle_generation;
        self.render.settle_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                let _ = this.update(cx, |view, cx| {
                    if view.render.settle_generation == generation && view.render.is_interacting {
                        view.render.is_interacting = false;
                        cx.notify();
                    }
                });
            },
        ));
    }

    pub(super) fn open_file_dialog(&self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open Image".into()),
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            if this
                .update_in(cx, |view, window, cx| {
                    view.open_selected_path(path.clone(), Some(window), cx);
                })
                .is_err()
            {
                let _ = this.update(cx, |view, cx| {
                    view.open_selected_path(path, None, cx);
                });
            }
        })
        .detach();
    }

    pub(super) fn spawn_metadata_task(
        &mut self,
        id: LoadId,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let Some(extractor) = &self.media.metadata_extractor else {
            return;
        };
        let is_secondary = matches!(
            self.session.snapshot().secondary_state,
            LoadState::Loading(sec_id) | LoadState::Ready { id: sec_id, .. } if *sec_id == id
        );
        let extractor = Arc::clone(extractor);
        let task = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let meta = cx
                .background_executor()
                .spawn(async move { extractor.extract(&path) })
                .await;
            if let Ok(meta) = meta {
                let _ = this.update(cx, |view, cx| {
                    if view.session.on_metadata(id, meta) {
                        cx.notify();
                    }
                });
            }
        });
        if is_secondary {
            self.media_jobs.active_secondary_metadata_task = Some(task);
        } else {
            self.media_jobs.active_primary_metadata_task = Some(task);
        }
    }

    pub(super) fn schedule_anim_tick(&mut self, id: LoadId, delay_ms: u32, cx: &mut Context<Self>) {
        let generation = self.session.snapshot().playback.animation.generation;
        let delay = u64::from(delay_ms.max(10));
        self.media_jobs.anim_tick_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                let _ = this.update(cx, |view, cx| {
                    let snap = view.session.snapshot();
                    if snap.playback.animation.playing
                        && snap.playback.animation.generation == generation
                    {
                        if let Some(anim) = &mut view.media_jobs.active_animation
                            && anim.load_id == id
                            && anim.advance_next().is_some()
                        {
                            view.render.presenter.evict_image(id);
                        }
                        let follow_up = view.session.on_anim_tick(id);
                        view.apply_effects_opt(follow_up, None, cx);
                        cx.notify();
                    }
                });
            },
        ));
    }

    pub(super) fn schedule_slideshow_tick(&mut self, interval_ms: u32, cx: &mut Context<Self>) {
        let generation = self.session.snapshot().playback.slideshow.generation;
        let delay = u64::from(interval_ms.max(100));
        self.media_jobs.slideshow_tick_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                let _ = this.update(cx, |view, cx| {
                    let snap = view.session.snapshot();
                    if snap.playback.slideshow.active
                        && snap.playback.slideshow.generation == generation
                    {
                        let follow_up = view.session.dispatch(Command::SlideshowTick);
                        view.apply_effects_opt(follow_up, None, cx);
                        cx.notify();
                    }
                });
            },
        ));
    }

    pub(super) fn spawn_update_check(&mut self, manual: bool, cx: &mut Context<Self>) {
        let Some(service) = self.update_service.clone() else {
            return;
        };
        let cfg = self.session.config().clone();
        self.update.update_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let state = cx
                    .background_executor()
                    .spawn(async move { service.check_updates(&cfg, manual) })
                    .await;
                let _ = this.update(cx, |view, cx| {
                    view.handle_update_check_result(state, cx);
                });
            },
        ));
    }

    pub(super) fn handle_update_check_result(
        &mut self,
        outcome: UpdateCheckOutcome,
        cx: &mut Context<Self>,
    ) {
        if outcome.attempted {
            let mut next_cfg = self.session.config().clone();
            next_cfg.last_update_check_unix_secs = outcome.checked_at_unix_secs;
            next_cfg.update_fail_count = outcome.next_fail_count;
            next_cfg.update_backoff_until_unix_secs = outcome.next_backoff_until_unix_secs;
            self.session.apply_config(next_cfg);
            self.host.persist_config(self.session.config());
        }
        let current_state = self.session.snapshot().update.state.clone();
        if matches!(
            current_state,
            UpdateState::Downloading(_) | UpdateState::ReadyToInstall(_)
        ) {
            // Never let an in-flight or background check overwrite an active download or
            // a verified update that is waiting for Restart & Update.
            cx.notify();
            return;
        }
        if let UpdateState::Available(info) = &outcome.state {
            self.ui_state.update_info = Some(info.clone());
        }
        self.set_verified_update(None);
        self.session.on_update_state(outcome.state);
        if self.session.config().update_mode.auto_download()
            && self
                .update_service
                .as_ref()
                .is_some_and(|service| service.can_start_download())
            && matches!(
                self.session.snapshot().update.state,
                UpdateState::Available(_)
            )
        {
            self.spawn_update_download(cx);
        }
        cx.notify();
    }

    pub(super) fn spawn_update_download(&mut self, cx: &mut Context<Self>) {
        if self.update.update_cancel.is_some() {
            return;
        }
        if !matches!(
            self.session.snapshot().update.state,
            UpdateState::Available(_) | UpdateState::Failed(_)
        ) {
            return;
        }
        let Some(info) = self.ui_state.update_info.clone() else {
            return;
        };
        let Some(service) = self.update_service.clone() else {
            self.session.on_update_state(UpdateState::Failed(
                "Update downloader is not available.".to_owned(),
            ));
            cx.notify();
            return;
        };
        if !service.can_start_download() {
            self.session.on_update_state(UpdateState::Failed(
                "Update downloader is not available.".to_owned(),
            ));
            cx.notify();
            return;
        }
        let cfg = self.session.config().clone();
        let handle = match service.start_download(&cfg, &info) {
            Ok(handle) => handle,
            Err(err) => {
                self.session.on_update_state(UpdateState::Failed(err));
                cx.notify();
                return;
            }
        };
        let UpdateDownloadHandle { events, cancel } = handle;
        self.update.update_cancel = Some(Arc::clone(&cancel));
        self.set_verified_update(None);
        self.session
            .on_update_state(UpdateState::Downloading(UpdateDownloadProgress {
                version: info.version,
                downloaded_bytes: 0,
                total_bytes: 0,
            }));
        cx.notify();
        self.update.update_download_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(40))
                        .await;
                    let mut batch = Vec::new();
                    let mut terminal = false;
                    let mut disconnected = false;
                    loop {
                        match events.try_recv() {
                            Ok(event) => {
                                let is_terminal = matches!(
                                    event,
                                    UpdateDownloadEvent::Verified { .. }
                                        | UpdateDownloadEvent::Failed(_)
                                        | UpdateDownloadEvent::Cancelled
                                );
                                batch.push(event);
                                if is_terminal {
                                    terminal = true;
                                    break;
                                }
                            }
                            Err(TryRecvError::Empty) => break,
                            Err(TryRecvError::Disconnected) => {
                                disconnected = true;
                                break;
                            }
                        }
                    }
                    if disconnected && !terminal {
                        batch.push(UpdateDownloadEvent::Failed(
                            "Update download stopped unexpectedly.".to_owned(),
                        ));
                        terminal = true;
                    }
                    if !batch.is_empty()
                        && this
                            .update(cx, |view, cx| {
                                for event in batch {
                                    view.handle_update_download_event(event, cx);
                                }
                            })
                            .is_err()
                    {
                        return;
                    }
                    if terminal {
                        return;
                    }
                }
            },
        ));
    }

    pub(super) fn cancel_update_download(&mut self, cx: &mut Context<Self>) {
        if let Some(cancel) = &self.update.update_cancel {
            cancel.store(true, Ordering::SeqCst);
            cx.notify();
        }
    }

    pub(super) fn handle_update_download_event(
        &mut self,
        event: UpdateDownloadEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            UpdateDownloadEvent::Progress {
                version,
                downloaded_bytes,
                total_bytes,
            } => {
                self.session
                    .on_update_state(UpdateState::Downloading(UpdateDownloadProgress {
                        version,
                        downloaded_bytes,
                        total_bytes,
                    }));
            }
            UpdateDownloadEvent::Verified { version } => {
                self.update.update_cancel = None;
                if let Some(info) = self
                    .ui_state
                    .update_info
                    .clone()
                    .filter(|info| info.version == version)
                {
                    self.set_verified_update(Some(info.clone()));
                    self.session
                        .on_update_state(UpdateState::ReadyToInstall(info));
                }
            }
            UpdateDownloadEvent::Failed(err) => {
                self.update.update_cancel = None;
                self.set_verified_update(None);
                self.session.on_update_state(UpdateState::Failed(err));
            }
            UpdateDownloadEvent::Cancelled => {
                self.update.update_cancel = None;
                self.set_verified_update(None);
                if let Some(info) = self.ui_state.update_info.clone() {
                    self.session.on_update_state(UpdateState::Available(info));
                } else {
                    self.session.on_update_state(UpdateState::Idle);
                }
            }
        }
        cx.notify();
    }

    fn current_update_info(&self) -> Option<UpdateInfo> {
        self.ui_state
            .update_info
            .clone()
            .or_else(|| match self.session.snapshot().update.state {
                UpdateState::ReadyToInstall(info) | UpdateState::Available(info) => {
                    Some(info.clone())
                }
                _ => None,
            })
    }

    pub(super) fn set_verified_update(&self, info: Option<UpdateInfo>) {
        if let Some(service) = &self.update_service {
            service.set_verified_update(info);
        }
    }

    pub(super) fn apply_update_and_restart(&mut self, cx: &mut Context<Self>) {
        let Some(info) = self.current_update_info() else {
            return;
        };
        let Some(service) = self.update_service.clone() else {
            self.session.on_update_state(UpdateState::Failed(
                "Update installer is not available.".to_owned(),
            ));
            cx.notify();
            return;
        };
        let cfg = self.session.config().clone();
        match service.apply_update(&cfg, &info) {
            Ok(true) => {
                self.update.skip_next_exit_auto_apply = true;
                self.update.update_cancel = None;
                self.set_verified_update(None);
                cx.quit();
            }
            Ok(false) => cx.notify(),
            Err(err) => {
                self.set_verified_update(None);
                self.session.on_update_state(UpdateState::Failed(err));
                cx.notify();
            }
        }
    }

    pub(super) fn restart_app_now(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.update_service.clone() else {
            return;
        };
        let cfg = self.session.config().clone();
        match service.restart_app(&cfg) {
            Ok(true) => {
                self.update.skip_next_exit_auto_apply = true;
                self.update.update_cancel = None;
                self.set_verified_update(None);
                cx.quit();
            }
            Ok(false) => cx.notify(),
            Err(err) => {
                self.show_ui_toast(err, cx);
            }
        }
    }

    pub(super) fn try_auto_apply_on_exit(&mut self) -> bool {
        if std::mem::take(&mut self.update.skip_next_exit_auto_apply) {
            return false;
        }
        let Some(service) = self.update_service.clone() else {
            return false;
        };
        if !service.can_auto_apply_on_exit()
            || !self.session.config().update_mode.auto_apply_on_exit()
        {
            return false;
        }
        let cfg = self.session.config().clone();
        let Some(result) = service.try_auto_apply_on_exit(&cfg) else {
            return false;
        };
        match result {
            Ok(true) => {
                self.session.on_update_state(UpdateState::Idle);
                true
            }
            _ => false,
        }
    }

    pub(super) fn finish_decode(
        &mut self,
        slot: DecodeTargetSlot,
        id: LoadId,
        path: &Path,
        decoded: Result<Arc<DecodedImage>, ImageError>,
        decode_ms: f64,
        cx: &mut Context<Self>,
    ) {
        match slot {
            DecodeTargetSlot::Primary => {
                let (changed, follow_up) = self.session.on_decoded_with_effects(id, decoded);
                if changed {
                    let snap = self.session.snapshot();
                    match snap.state {
                        LoadState::Ready { image, .. } => {
                            log::info!(
                                "decoded image path={} dims={}x{} elapsed_ms={decode_ms:.1}",
                                redact_path_for_log(path, self.debug_log),
                                image.width,
                                image.height
                            );
                            self.telemetry
                                .mark_decoded(decode_ms, image.width, image.height);
                            self.probe_animation_if_applicable(id, path, cx);
                        }
                        LoadState::Failed { error, .. } => {
                            log::warn!(
                                "failed to decode image path={}: {}",
                                redact_path_for_log(path, self.debug_log),
                                format_image_error_for_log(error, self.debug_log)
                            );
                        }
                        LoadState::Empty | LoadState::Loading(_) => {}
                    }
                    self.apply_effects_opt(follow_up, None, cx);
                    cx.notify();
                }
            }
            DecodeTargetSlot::Secondary => {
                if self.session.on_secondary_decoded(id, decoded) {
                    let follow_up = self.session.drain_effects();
                    self.apply_effects_opt(follow_up, None, cx);
                    cx.notify();
                }
            }
        }
    }

    pub(super) fn probe_animation_if_applicable(
        &mut self,
        id: LoadId,
        path: &Path,
        cx: &mut Context<Self>,
    ) {
        let Some(opener) = &self.media.animation_opener else {
            return;
        };
        let Some(format) = FormatKind::from_path(path) else {
            return;
        };
        if !matches!(format, FormatKind::Gif | FormatKind::Webp | FormatKind::Png) {
            return;
        }
        let opener = Arc::clone(opener);
        let path_owned = path.to_path_buf();
        self.media_jobs.active_anim_probe_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let opened = cx
                    .background_executor()
                    .spawn(async move {
                        let Ok(Some(mut stream)) = opener.open_animation(&path_owned) else {
                            return None;
                        };
                        let hint_count = stream.frame_count_hint();
                        let first = stream.next_frame().ok().flatten()?;
                        Some((stream, hint_count, first))
                    })
                    .await;
                if let Some((stream, hint_count, first)) = opened {
                    let _ = this.update(cx, |view, cx| {
                        let is_active_primary = matches!(
                            view.session.snapshot().state,
                            LoadState::Ready { id: active_id, .. } if *active_id == id
                        );
                        if !is_active_primary {
                            return;
                        }
                        let delay_ms = first.delay_ms.max(10);
                        let frame_count = hint_count.unwrap_or(2).max(2);
                        view.media_jobs.active_animation =
                            Some(ActiveAnimation::new(id, stream, format, first));
                        let effects = view.session.set_animation_info(id, frame_count, delay_ms);
                        view.apply_effects_opt(effects, None, cx);
                        cx.notify();
                    });
                }
            },
        ));
    }

    pub(super) fn consume_prefetched_decode(
        &mut self,
        slot: DecodeTargetSlot,
        id: LoadId,
        path: PathBuf,
        receiver: Receiver<(Result<Arc<DecodedImage>, ImageError>, f64)>,
        cx: &mut Context<Self>,
    ) {
        match receiver.try_recv() {
            Ok((decoded, decode_ms)) => {
                self.finish_decode(slot, id, &path, decoded, decode_ms, cx);
            }
            Err(TryRecvError::Empty) => {
                let decoder = Arc::clone(&self.media.decoder);
                let path_for_bg = path.clone();
                let task = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                    let result = cx
                        .background_executor()
                        .spawn(async move {
                            match receiver.recv() {
                                Ok(pair) => pair,
                                Err(_) => {
                                    let started = Instant::now();
                                    let decoded = decoder.decode_path(&path_for_bg).map(Arc::new);
                                    (decoded, started.elapsed().as_secs_f64() * 1000.0)
                                }
                            }
                        })
                        .await;
                    let _ = this.update(cx, |view, cx| {
                        view.finish_decode(slot, id, &path, result.0, result.1, cx);
                    });
                });
                self.set_slot_decode_task(slot, task);
            }
            Err(TryRecvError::Disconnected) => {
                self.spawn_decode_task(slot, id, path, cx);
            }
        }
    }

    pub(super) fn spawn_decode_task(
        &mut self,
        slot: DecodeTargetSlot,
        id: LoadId,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let decoder = Arc::clone(&self.media.decoder);
        let path_for_bg = path.clone();
        // Latest-wins per slot: assigning a new Task cancels only the stale task for that slot.
        let task = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let started = Instant::now();
                    let decoded = decoder.decode_path(&path_for_bg).map(Arc::new);
                    let decode_ms = started.elapsed().as_secs_f64() * 1000.0;
                    (decoded, decode_ms)
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                view.finish_decode(slot, id, &path, result.0, result.1, cx);
            });
        });
        self.set_slot_decode_task(slot, task);
    }

    pub(super) fn spawn_export_diagnostics(&mut self, cx: &mut Context<Self>) {
        let host = Arc::clone(&self.host);
        let config = self.session.config().clone();
        let gpu_backend = self.render.backend_name.clone();
        let debug_log = config.debug_log || self.debug_log;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = cx
                .background_executor()
                .spawn(async move { host.export_diagnostics_bundle(&config, &gpu_backend) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.finish_export_diagnostics(result, debug_log, cx);
            });
        })
        .detach();
    }

    fn finish_export_diagnostics(
        &mut self,
        result: Result<PathBuf, String>,
        debug_log: bool,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(zip_path) => {
                let file_name = zip_path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| zip_path.display().to_string());
                let msg = format_diagnostics_export_toast(&self.translator, &file_name, debug_log);
                self.show_ui_toast(msg, cx);
                let host = Arc::clone(&self.host);
                cx.background_executor()
                    .spawn(async move {
                        host.reveal_in_file_manager(&zip_path);
                    })
                    .detach();
            }
            Err(err) => {
                let msg = format_diagnostics_export_error_toast(&self.translator, &err);
                self.show_ui_toast(msg, cx);
            }
        }
    }
}
