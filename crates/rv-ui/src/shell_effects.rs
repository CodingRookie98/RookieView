// SPDX-License-Identifier: GPL-3.0-only
//! Helper types, telemetry/port definitions, animation stream stepping, and session utilities
//! extracted from `shell.rs` to keep the GPUI view module focused and concise.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::OnceLock;
use std::time::Duration;

use gpui::{AsyncApp, Context, PathPromptOptions, WeakEntity, Window};
use rv_core::{
    Command, DocumentList, Effect, FormatKind, ImageError, LoadId, LoadState, OpenTargetKind,
    SlideshowTransition, ViewerSession, classify_open_path,
};

use super::ViewerShell;
use crate::error_format::{format_diagnostics_export_error_toast, format_diagnostics_export_toast};

mod shell_effects_types;
pub(crate) use shell_effects_types::{ActiveAnimation, SurfaceRenderKey};
pub use shell_effects_types::{
    ArchiveServicePort, ExternalToolStatus, HostPlatform, MediaPipelinePorts, NeighborPrefetcher,
    NoopHostPlatform, NoopTelemetry, PixelTransformFn, PrefetchedDecode, ShellConfig,
    ShellTelemetry, SurfaceProviderInit, SurfaceProviderPoller, ThumbnailFrame, ThumbnailOutcome,
    ThumbnailProvider, UpdateDownloadEvent, UpdateDownloadHandle, UpdateService, WhatsNewConfig,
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
    let is_dir = path.is_dir();
    match classify_open_path(&path, is_dir) {
        OpenTargetKind::Directory => {
            let list = DocumentList::from_dir(&path)?;
            Ok(session.with_open_list_sorted(list))
        }
        OpenTargetKind::ImageFile(_) => {
            let effects = match DocumentList::from_file(&path) {
                Ok(list) => session.with_open_list_sorted(list),
                Err(_) => session.dispatch(Command::OpenPath(path)),
            };
            Ok(effects)
        }
        OpenTargetKind::ArchiveFile(format) => Err(ImageError::Archive(
            rv_core::ArchiveErrorKind::UnsupportedCompression,
            format!("archive open requires the archive service port ({format:?})"),
        )),
        OpenTargetKind::Unsupported => Err(ImageError::Unsupported(format!(
            "unsupported open target: {}",
            path.display()
        ))),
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
        ImageError::Archive(kind, _) => format!("archive error ({kind:?})"),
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

    pub(super) fn drop_transition_images(images: Vec<Arc<gpui::RenderImage>>, window: &mut Window) {
        for image in images {
            let _ = window.drop_image(image);
        }
    }

    pub(super) fn cancel_slideshow_transition(&mut self, window: &mut Window) {
        let dropped = self.render.transition.cancel();
        Self::drop_transition_images(dropped, window);
    }

    pub(super) fn reconcile_slideshow_transition(&mut self, cmd: &Command, window: &mut Window) {
        let invalidate = {
            let snap = self.session.snapshot();
            let slideshow = &snap.playback.slideshow;
            !slideshow.active
                || slideshow.transition == SlideshowTransition::None
                || matches!(cmd, Command::SlideshowStart { .. })
                || self
                    .render
                    .transition
                    .active_kind()
                    .is_some_and(|kind| kind != slideshow.transition)
        };
        if invalidate {
            self.cancel_slideshow_transition(window);
        }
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
