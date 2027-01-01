// SPDX-License-Identifier: GPL-3.0-only
//! Decode selection and primary/secondary decode-effect orchestration extracted from shell.rs.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Instant;

use gpui::{AsyncApp, Context, WeakEntity, Window};
use rv_core::{ArchiveFormat, DecodedImage, FormatKind, ImageError, LoadId, LoadState};

use super::{
    ActiveAnimation, DecodeTargetSlot, ViewerShell, decode_slot_for_id, format_image_error_for_log,
    open_path_in_session, redact_path_for_log,
};

impl ViewerShell {
    /// Open an archive handed to the process at startup through the same guided runtime as
    /// File -> Open: async listing, password modal, and localized error panel.
    pub fn open_startup_archive(
        &mut self,
        path: PathBuf,
        format: ArchiveFormat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_archive_path(path, format, Vec::new(), Some(window), cx);
    }

    pub(super) fn open_selected_path(
        &mut self,
        path: PathBuf,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if !path.is_dir()
            && let Some(format) = rv_core::ArchiveFormat::from_path(&path)
        {
            self.open_archive_path(path, format, Vec::new(), window.as_deref_mut(), cx);
            return;
        }
        self.ui_state.archive.clear_session_secrets();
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
        self.sync_prefetch_cache_scope();
        self.apply_effects_opt(effects, window.as_deref_mut(), cx);
        self.refresh_paired_candidates(cx);
        cx.notify();
        if let Some(win) = window {
            self.sync_title_if_changed(win);
        }
    }

    pub(super) fn handle_decode_effect(
        &mut self,
        id: LoadId,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let slot = decode_slot_for_id(&self.session, id);
        match slot {
            DecodeTargetSlot::Primary => {
                self.clear_animation_state();
                if let Some(old_id) = self.render.last_primary_id.replace(id)
                    && old_id != id
                {
                    self.render.presenter.evict_image(old_id);
                }
            }
            DecodeTargetSlot::Secondary => {
                if let Some(old_id) = self.render.last_secondary_id.replace(id)
                    && old_id != id
                {
                    self.render.presenter.evict_image(old_id);
                }
            }
        }
        self.render.last_render_key = None;

        if slot == DecodeTargetSlot::Primary
            && let Some(prefetched) = self.media_jobs.prefetched.take()
            && prefetched.id == id
        {
            self.consume_prefetched_decode(slot, id, path, prefetched.receiver, cx);
            return;
        }

        if let Some(pool) = &self.media.prefetch_pool
            && let Some(cached) = pool.take_if_ready(&path)
        {
            self.finish_decode(slot, id, &path, Ok(cached), 0.0, cx);
            return;
        }

        self.spawn_decode_task(slot, id, path, cx);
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
                            if !snap.document.is_archive_session
                                && snap.document.current_path.is_some()
                            {
                                self.probe_animation_if_applicable(id, path, cx);
                            }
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
}
