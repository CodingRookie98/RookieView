// SPDX-License-Identifier: GPL-3.0-only
//! Helper types, telemetry/port definitions, animation stream stepping, and session utilities
//! extracted from `shell.rs` to keep the GPUI view module focused and concise.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use gpui::{App, AsyncApp, Context, PathPromptOptions, WeakEntity, Window};
use rv_core::ports::{AnimatedImageStream, AnimationOpener, MetadataExtractor};
use rv_core::{
    AppConfig, BookmarkEntry, Command, DecodedImage, DeleteFileError, DeleteMode, DocumentList,
    Effect, FormatKind, ImageDecoder, ImageError, ImageTransform, LoadId, LoadState, ReadingMode,
    ResampleFilterKind, UpdateCheckOutcome, UpdateDownloadProgress, UpdateInfo, UpdateState,
    ViewerSession, WhatsNewPresentation,
};

use super::ViewerShell;
use crate::presenter::ViewportSurfaceProvider;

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

/// Pixel transform callback signature injected by the composition root (`rv-app`).
pub type PixelTransformFn =
    fn(ImageTransform, u32, u32, &[u8]) -> Result<(u32, u32, Vec<u8>), ImageError>;

/// Initialized GPU offscreen surface provider and its adapter backend name.
pub struct SurfaceProviderInit {
    pub provider: Box<dyn ViewportSurfaceProvider>,
    pub backend_name: String,
}

/// Non-blocking poller returning the initialized GPU surface provider once ready.
pub type SurfaceProviderPoller = Box<dyn FnMut() -> Option<Result<SurfaceProviderInit, String>>>;

/// Blocking update-manifest check callback invoked on a background thread.
pub type UpdateCheckerFn = Arc<dyn Fn(&AppConfig, bool) -> UpdateCheckOutcome + Send + Sync>;

/// Event emitted by a background update download while it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateDownloadEvent {
    /// Streaming progress update.
    Progress {
        version: String,
        downloaded_bytes: u64,
        total_bytes: u64,
    },
    /// Asset downloaded, size-checked, SHA-256-verified, and staged.
    Verified { version: String },
    /// Download, verification, or extraction failed.
    Failed(String),
    /// Download was cancelled by the user.
    Cancelled,
}

/// Handle returned by [`StartUpdateDownloadFn`] to observe progress and cancel.
pub struct UpdateDownloadHandle {
    pub events: Receiver<UpdateDownloadEvent>,
    pub cancel: Arc<AtomicBool>,
}

/// Starts a background verified download and returns its event/cancel handle.
pub type StartUpdateDownloadFn =
    Arc<dyn Fn(&AppConfig, &UpdateInfo) -> Result<UpdateDownloadHandle, String> + Send + Sync>;

/// Applies a verified update; `Ok(true)` means the shell should close so the helper runs.
pub type ApplyUpdateFn = Arc<dyn Fn(&AppConfig, &UpdateInfo) -> Result<bool, String> + Send + Sync>;

/// One-shot latch shared by the shell and app-quit hook for `AutoApplyOnExit`.
#[derive(Debug, Default)]
pub struct ExitAutoApplyGate {
    attempted: AtomicBool,
}

impl ExitAutoApplyGate {
    /// Creates a fresh, unclaimed exit gate.
    pub fn new() -> Self {
        Self::default()
    }

    fn try_claim(&self) -> bool {
        self.attempted
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }
}

/// Claims the exit auto-apply gate, consumes the ready update, and runs `apply` at most once.
pub fn attempt_exit_auto_apply(
    gate: &ExitAutoApplyGate,
    ready_update: &Mutex<Option<UpdateInfo>>,
    apply: impl FnOnce(&UpdateInfo) -> Result<bool, String>,
) -> Option<(UpdateInfo, Result<bool, String>)> {
    if !gate.try_claim() {
        return None;
    }
    let info = ready_update
        .lock()
        .ok()
        .and_then(|mut guard| guard.take())?;
    let result = apply(&info);
    Some((info, result))
}

/// Restarts the app without an update; `Ok(true)` means the shell should close.
pub type RestartAppFn = Arc<dyn Fn(&AppConfig) -> Result<bool, String> + Send + Sync>;

/// Application configuration persistence callback invoked when settings change.
pub type PersistConfigFn = Arc<dyn Fn(&AppConfig) + Send + Sync>;

/// OS logs-directory launcher callback invoked for [`Effect::OpenLogsDir`].
pub type OpenLogsDirFn = Arc<dyn Fn() + Send + Sync>;

/// Bookmark persistence callback invoked when bookmarks change.
pub type PersistBookmarksFn = Arc<dyn Fn(&[BookmarkEntry]) + Send + Sync>;

/// Platform file deletion callback (Recycle Bin / Trash or permanent removal).
pub type DeleteFileFn = Arc<dyn Fn(&Path, DeleteMode) -> Result<(), DeleteFileError> + Send + Sync>;

/// Window spawning callback invoked for [`Effect::SpawnWindow`].
pub type SpawnWindowFn = Rc<dyn Fn(Option<PathBuf>, &mut App)>;

/// Platform window always-on-top callback invoked for [`Effect::SetAlwaysOnTop`].
pub type SetAlwaysOnTopFn = Rc<dyn Fn(&mut Window, bool)>;

/// Platform window maximize/restore toggle callback.
pub type ToggleMaximizeFn = Rc<dyn Fn(&mut Window)>;

/// Neighbor image prefetcher port injected by `rv-app`.
pub trait NeighborPrefetcher: Send + Sync {
    /// Enqueue neighbor paths for background decoding at `generation`.
    fn request_neighbors(&self, generation: u64, paths: Vec<PathBuf>);
    /// Take an already-decoded neighbor image if ready.
    fn take_if_ready(&self, path: &Path) -> Option<Arc<DecodedImage>>;
    /// Cancel queued prefetch work older than `generation`.
    fn cancel_older_than(&self, generation: u64);
}

/// Telemetry hooks for startup/first-frame/zoom/pan timing (`RV_TIMING=1`).
pub trait ShellTelemetry {
    fn mark(&self, label: &str);
    fn mark_decoded(&self, decode_ms: f64, width: u32, height: u32);
    fn mark_zoom(&self, zoom: f32);
    fn mark_pan(&self, offset_x: f32, offset_y: f32);
    fn schedule_first_frame(&self, window: &mut Window);
}

/// Default silent [`ShellTelemetry`] implementation.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopTelemetry;

impl ShellTelemetry for NoopTelemetry {
    fn mark(&self, _label: &str) {}
    fn mark_decoded(&self, _decode_ms: f64, _width: u32, _height: u32) {}
    fn mark_zoom(&self, _zoom: f32) {}
    fn mark_pan(&self, _offset_x: f32, _offset_y: f32) {}
    fn schedule_first_frame(&self, _window: &mut Window) {}
}

/// Pre-started background decode handle created before GPUI window initialization completes.
pub struct PrefetchedDecode {
    pub id: LoadId,
    pub receiver: Receiver<(Result<Arc<DecodedImage>, ImageError>, f64)>,
}

/// Dependencies injected into `ViewerShell` from the composition root.
pub struct ShellConfig {
    pub decoder: Arc<dyn ImageDecoder>,
    pub transformer: PixelTransformFn,
    pub telemetry: Rc<dyn ShellTelemetry>,
    pub version: &'static str,
    pub prefetched: Option<PrefetchedDecode>,
    pub app_config: AppConfig,
    pub bookmarks: Vec<BookmarkEntry>,
    pub surface_poller: Option<SurfaceProviderPoller>,
    pub prefetch_pool: Option<Arc<dyn NeighborPrefetcher>>,
    pub metadata_extractor: Option<Arc<dyn MetadataExtractor>>,
    pub animation_opener: Option<Arc<dyn AnimationOpener>>,
    pub update_checker: Option<UpdateCheckerFn>,
    pub initial_update_rx: Option<Receiver<UpdateCheckOutcome>>,
    pub start_update_download: Option<StartUpdateDownloadFn>,
    pub apply_update: Option<ApplyUpdateFn>,
    pub restart_app: Option<RestartAppFn>,
    pub startup_whats_new: WhatsNewPresentation,
    pub auto_apply_on_exit_allowed: bool,
    pub ready_update: Option<Arc<Mutex<Option<UpdateInfo>>>>,
    pub exit_auto_apply_gate: Arc<ExitAutoApplyGate>,
    pub persist_bookmarks: Option<PersistBookmarksFn>,
    pub persist_config: Option<PersistConfigFn>,
    pub delete_file: Option<DeleteFileFn>,
    pub open_logs_dir: Option<OpenLogsDirFn>,
    pub debug_log: bool,
    pub spawn_window: Option<SpawnWindowFn>,
    pub set_always_on_top: Option<SetAlwaysOnTopFn>,
    pub toggle_maximize: Option<ToggleMaximizeFn>,
    pub on_first_frame: Option<Rc<dyn Fn()>>,
}

impl ShellConfig {
    /// Construct a minimal [`ShellConfig`] with default app config and optional adapters unset.
    pub fn minimal(
        decoder: Arc<dyn ImageDecoder>,
        transformer: PixelTransformFn,
        telemetry: Rc<dyn ShellTelemetry>,
        version: &'static str,
    ) -> Self {
        Self {
            decoder,
            transformer,
            telemetry,
            version,
            prefetched: None,
            app_config: AppConfig::default(),
            bookmarks: Vec::new(),
            surface_poller: None,
            prefetch_pool: None,
            metadata_extractor: None,
            animation_opener: None,
            update_checker: None,
            initial_update_rx: None,
            start_update_download: None,
            apply_update: None,
            restart_app: None,
            startup_whats_new: WhatsNewPresentation::None,
            auto_apply_on_exit_allowed: false,
            ready_update: None,
            exit_auto_apply_gate: Arc::new(ExitAutoApplyGate::new()),
            persist_bookmarks: None,
            persist_config: None,
            delete_file: None,
            open_logs_dir: None,
            debug_log: false,
            spawn_window: None,
            set_always_on_top: None,
            toggle_maximize: None,
            on_first_frame: None,
        }
    }
}

/// Cache key preventing redundant GPU surface renders and readbacks on static frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SurfaceRenderKey {
    primary_id: LoadId,
    secondary_id: Option<LoadId>,
    anim_frame_seq: u64,
    transform: ImageTransform,
    reading_mode: ReadingMode,
    zoom_bits: u32,
    pan_x_bits: u32,
    pan_y_bits: u32,
    phys_width: u32,
    phys_height: u32,
    filter: ResampleFilterKind,
    is_interacting: bool,
    checkerboard: bool,
    canvas_bg: u32,
    using_gpu_provider: bool,
}

impl SurfaceRenderKey {
    #[expect(
        clippy::too_many_arguments,
        reason = "exact value-equality snapshot of all SurfaceRenderRequest inputs"
    )]
    pub(crate) fn new(
        primary_id: LoadId,
        secondary_id: Option<LoadId>,
        anim_frame_seq: u64,
        transform: ImageTransform,
        reading_mode: ReadingMode,
        zoom: f32,
        pan_x: f32,
        pan_y: f32,
        phys_width: u32,
        phys_height: u32,
        filter: ResampleFilterKind,
        is_interacting: bool,
        checkerboard: bool,
        canvas_bg: u32,
        using_gpu_provider: bool,
    ) -> Self {
        Self {
            primary_id,
            secondary_id,
            anim_frame_seq,
            transform,
            reading_mode,
            zoom_bits: zoom.to_bits(),
            pan_x_bits: pan_x.to_bits(),
            pan_y_bits: pan_y.to_bits(),
            phys_width,
            phys_height,
            filter,
            is_interacting,
            checkerboard,
            canvas_bg,
            using_gpu_provider,
        }
    }
}

/// Active multi-frame animation stream retained for the current primary image.
pub(crate) struct ActiveAnimation {
    pub(crate) load_id: LoadId,
    pub(crate) stream: Box<dyn AnimatedImageStream>,
    pub(crate) current_frame: Option<Arc<DecodedImage>>,
    pub(crate) format: FormatKind,
    pub(crate) frame_seq: u64,
}

impl ActiveAnimation {
    pub(crate) fn new(
        load_id: LoadId,
        stream: Box<dyn AnimatedImageStream>,
        format: FormatKind,
        first_frame: rv_core::AnimationFrame,
    ) -> Self {
        let decoded = Arc::new(DecodedImage {
            width: first_frame.width,
            height: first_frame.height,
            rgba8: first_frame.rgba8.to_vec(),
            format,
        });
        Self {
            load_id,
            stream,
            current_frame: Some(decoded),
            format,
            frame_seq: 1,
        }
    }

    /// Pull the next animation frame (looping via `reset` on EOF) and return its delay in ms.
    pub(crate) fn advance_next(&mut self) -> Option<u32> {
        let next = match self.stream.next_frame() {
            Ok(Some(frame)) => Some(frame),
            Ok(None) => {
                if self.stream.reset().is_err() {
                    return None;
                }
                self.stream.next_frame().ok().flatten()
            }
            Err(_) => None,
        }?;
        let delay_ms = next.delay_ms.max(10);
        self.current_frame = Some(Arc::new(DecodedImage {
            width: next.width,
            height: next.height,
            rgba8: next.rgba8.to_vec(),
            format: self.format,
        }));
        self.frame_seq = self.frame_seq.wrapping_add(1);
        Some(delay_ms)
    }

    /// Reset stream to frame 0 and pull the initial frame.
    pub(crate) fn reset_to_first(&mut self) -> Option<u32> {
        self.seek_to_frame(0)
    }

    /// Seek stream to zero-based `target_index` while retaining only one decoded frame in memory.
    pub(crate) fn seek_to_frame(&mut self, target_index: usize) -> Option<u32> {
        if self.stream.reset().is_err() {
            return None;
        }
        let mut chosen = None;
        for idx in 0..=target_index {
            match self.stream.next_frame() {
                Ok(Some(frame)) => {
                    chosen = Some(frame);
                    if idx == target_index {
                        break;
                    }
                }
                Ok(None) => break,
                Err(_) => return None,
            }
        }
        let frame = chosen?;
        let delay_ms = frame.delay_ms.max(10);
        self.current_frame = Some(Arc::new(DecodedImage {
            width: frame.width,
            height: frame.height,
            rgba8: frame.rgba8.to_vec(),
            format: self.format,
        }));
        self.frame_seq = self.frame_seq.wrapping_add(1);
        Some(delay_ms)
    }
}

pub(crate) fn redact_path_for_log(path: &Path, debug_log: bool) -> String {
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
        self.gpu_poll_task = Some(cx.spawn(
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
                                view.surface_poller.is_none()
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
        self.initial_update_task = Some(cx.spawn(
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
        self.is_interacting = true;
        self.settle_generation = self.settle_generation.wrapping_add(1);
        let generation = self.settle_generation;
        self.settle_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                let _ = this.update(cx, |view, cx| {
                    if view.settle_generation == generation && view.is_interacting {
                        view.is_interacting = false;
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
        let Some(extractor) = &self.metadata_extractor else {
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
            self.active_secondary_metadata_task = Some(task);
        } else {
            self.active_primary_metadata_task = Some(task);
        }
    }

    pub(super) fn schedule_anim_tick(&mut self, id: LoadId, delay_ms: u32, cx: &mut Context<Self>) {
        let generation = self.session.snapshot().animation.generation;
        let delay = u64::from(delay_ms.max(10));
        self.anim_tick_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                let _ = this.update(cx, |view, cx| {
                    let snap = view.session.snapshot();
                    if snap.animation.playing && snap.animation.generation == generation {
                        if let Some(anim) = &mut view.active_animation
                            && anim.load_id == id
                            && anim.advance_next().is_some()
                        {
                            view.presenter.evict_image(id);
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
        let generation = self.session.snapshot().slideshow.generation;
        let delay = u64::from(interval_ms.max(100));
        self.slideshow_tick_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                let _ = this.update(cx, |view, cx| {
                    let snap = view.session.snapshot();
                    if snap.slideshow.active && snap.slideshow.generation == generation {
                        let follow_up = view.session.dispatch(Command::SlideshowTick);
                        view.apply_effects_opt(follow_up, None, cx);
                        cx.notify();
                    }
                });
            },
        ));
    }

    pub(super) fn spawn_update_check(&mut self, manual: bool, cx: &mut Context<Self>) {
        let Some(checker) = &self.update_checker else {
            return;
        };
        let checker = Arc::clone(checker);
        let cfg = self.session.config().clone();
        self.update_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let state = cx
                    .background_executor()
                    .spawn(async move { checker(&cfg, manual) })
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
            if let Some(persist) = &self.persist_config {
                persist(self.session.config());
            }
        }
        let current_state = self.session.snapshot().update_state.clone();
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
        self.set_ready_update(None);
        self.session.on_update_state(outcome.state);
        if self.session.config().update_mode.auto_download()
            && self.start_update_download.is_some()
            && matches!(
                self.session.snapshot().update_state,
                UpdateState::Available(_)
            )
        {
            self.spawn_update_download(cx);
        }
        cx.notify();
    }

    pub(super) fn spawn_update_download(&mut self, cx: &mut Context<Self>) {
        if self.update_cancel.is_some() {
            return;
        }
        if !matches!(
            self.session.snapshot().update_state,
            UpdateState::Available(_) | UpdateState::Failed(_)
        ) {
            return;
        }
        let Some(info) = self.ui_state.update_info.clone() else {
            return;
        };
        let Some(starter) = self.start_update_download.clone() else {
            self.session.on_update_state(UpdateState::Failed(
                "Update downloader is not available.".to_owned(),
            ));
            cx.notify();
            return;
        };
        let cfg = self.session.config().clone();
        let handle = match starter(&cfg, &info) {
            Ok(handle) => handle,
            Err(err) => {
                self.session.on_update_state(UpdateState::Failed(err));
                cx.notify();
                return;
            }
        };
        let UpdateDownloadHandle { events, cancel } = handle;
        self.update_cancel = Some(Arc::clone(&cancel));
        self.set_ready_update(None);
        self.session
            .on_update_state(UpdateState::Downloading(UpdateDownloadProgress {
                version: info.version,
                downloaded_bytes: 0,
                total_bytes: 0,
            }));
        cx.notify();
        self.update_download_task = Some(cx.spawn(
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
        if let Some(cancel) = &self.update_cancel {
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
                self.update_cancel = None;
                if let Some(info) = self
                    .ui_state
                    .update_info
                    .clone()
                    .filter(|info| info.version == version)
                {
                    self.set_ready_update(Some(info.clone()));
                    self.session
                        .on_update_state(UpdateState::ReadyToInstall(info));
                }
            }
            UpdateDownloadEvent::Failed(err) => {
                self.update_cancel = None;
                self.set_ready_update(None);
                self.session.on_update_state(UpdateState::Failed(err));
            }
            UpdateDownloadEvent::Cancelled => {
                self.update_cancel = None;
                self.set_ready_update(None);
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
            .or_else(|| match self.session.snapshot().update_state {
                UpdateState::ReadyToInstall(info) | UpdateState::Available(info) => {
                    Some(info.clone())
                }
                _ => None,
            })
    }

    pub(super) fn set_ready_update(&self, info: Option<UpdateInfo>) {
        if let Some(slot) = &self.ready_update
            && let Ok(mut guard) = slot.lock()
        {
            *guard = info;
        }
    }

    pub(super) fn apply_update_and_restart(&mut self, cx: &mut Context<Self>) {
        let Some(info) = self.current_update_info() else {
            return;
        };
        let Some(apply) = self.apply_update.clone() else {
            self.session.on_update_state(UpdateState::Failed(
                "Update installer is not available.".to_owned(),
            ));
            cx.notify();
            return;
        };
        let cfg = self.session.config().clone();
        match apply(&cfg, &info) {
            Ok(true) => {
                self.skip_next_exit_auto_apply = true;
                self.update_cancel = None;
                self.set_ready_update(None);
                cx.quit();
            }
            Ok(false) => cx.notify(),
            Err(err) => {
                self.set_ready_update(None);
                self.session.on_update_state(UpdateState::Failed(err));
                cx.notify();
            }
        }
    }

    pub(super) fn restart_app_now(&mut self, cx: &mut Context<Self>) {
        let Some(restart) = self.restart_app.clone() else {
            return;
        };
        let cfg = self.session.config().clone();
        match restart(&cfg) {
            Ok(true) => {
                self.skip_next_exit_auto_apply = true;
                self.update_cancel = None;
                self.set_ready_update(None);
                cx.quit();
            }
            Ok(false) => cx.notify(),
            Err(err) => {
                self.show_ui_toast(err, cx);
            }
        }
    }

    pub(super) fn try_auto_apply_on_exit(&mut self) -> bool {
        if std::mem::take(&mut self.skip_next_exit_auto_apply) {
            return false;
        }
        if !self.auto_apply_on_exit_allowed
            || !self.session.config().update_mode.auto_apply_on_exit()
        {
            return false;
        }
        let Some(apply) = self.apply_update.clone() else {
            return false;
        };
        let Some(ready_update) = self.ready_update.as_ref() else {
            return false;
        };
        let cfg = self.session.config().clone();
        let Some((info, result)) =
            attempt_exit_auto_apply(&self.exit_auto_apply_gate, ready_update, |info| {
                apply(&cfg, info)
            })
        else {
            return false;
        };
        match result {
            Ok(true) => {
                self.session.on_update_state(UpdateState::Idle);
                true
            }
            _ => {
                self.set_ready_update(Some(info));
                false
            }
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
        let Some(opener) = &self.animation_opener else {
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
        self.active_anim_probe_task = Some(cx.spawn(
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
                        view.active_animation =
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
                let decoder = Arc::clone(&self.decoder);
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
        let decoder = Arc::clone(&self.decoder);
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

#[cfg(test)]
mod tests {
    use super::*;
    use rv_core::{AnimationFrame, DocumentList, ReadingMode};
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock should be after Unix epoch")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "rookieview-rv-ui-{label}-{}-{id}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    struct MockAnimStream {
        cursor: usize,
        frames: Vec<AnimationFrame>,
    }

    impl AnimatedImageStream for MockAnimStream {
        fn frame_count_hint(&self) -> Option<usize> {
            None
        }

        fn loop_count(&self) -> Option<u32> {
            Some(0)
        }

        fn next_frame(&mut self) -> Result<Option<AnimationFrame>, ImageError> {
            if self.cursor >= self.frames.len() {
                return Ok(None);
            }
            let frame = self.frames[self.cursor].clone();
            self.cursor += 1;
            Ok(Some(frame))
        }

        fn reset(&mut self) -> Result<(), ImageError> {
            self.cursor = 0;
            Ok(())
        }
    }

    #[test]
    fn active_animation_streams_and_loops_even_when_frame_count_hint_is_none() {
        let f0 = AnimationFrame {
            index: 0,
            width: 1,
            height: 1,
            rgba8: Arc::from([10, 0, 0, 255]),
            delay_ms: 40,
        };
        let f1 = AnimationFrame {
            index: 1,
            width: 1,
            height: 1,
            rgba8: Arc::from([20, 0, 0, 255]),
            delay_ms: 80,
        };
        let mut stream = Box::new(MockAnimStream {
            cursor: 0,
            frames: vec![f0, f1],
        });
        assert_eq!(stream.frame_count_hint(), None);
        let first = stream
            .next_frame()
            .expect("first frame")
            .expect("frame 0 present");
        let mut anim = ActiveAnimation::new(LoadId::new(1), stream, FormatKind::Gif, first);
        assert_eq!(anim.frame_seq, 1);
        assert_eq!(anim.current_frame.as_ref().expect("f0").rgba8[0], 10);

        assert_eq!(anim.advance_next(), Some(80));
        assert_eq!(anim.frame_seq, 2);
        assert_eq!(anim.current_frame.as_ref().expect("f1").rgba8[0], 20);

        // EOF loops back via reset() to frame 0
        assert_eq!(anim.advance_next(), Some(40));
        assert_eq!(anim.frame_seq, 3);
        assert_eq!(anim.current_frame.as_ref().expect("loop f0").rgba8[0], 10);

        // Reset restores frame 0
        assert_eq!(anim.reset_to_first(), Some(40));
        assert_eq!(anim.frame_seq, 4);
        assert_eq!(anim.current_frame.as_ref().expect("reset f0").rgba8[0], 10);

        // Seek directly to frame 1 (e.g. AnimPrevFrame / AnimLastFrame)
        assert_eq!(anim.seek_to_frame(1), Some(80));
        assert_eq!(anim.frame_seq, 5);
        assert_eq!(anim.current_frame.as_ref().expect("seek f1").rgba8[0], 20);
    }

    #[test]
    fn decode_slot_for_id_distinguishes_primary_and_secondary_in_dual_page_mode() {
        let dir = TempDir::new("dual-slot");
        let p1 = dir.path().join("1.png");
        let p2 = dir.path().join("2.png");
        fs::write(&p1, b"1").expect("write p1");
        fs::write(&p2, b"2").expect("write p2");

        let list = DocumentList::from_paths(vec![p1, p2], Some(0));
        let (mut session, _) = ViewerSession::from_document_list(list);
        let effects = session.dispatch(Command::SetReadingMode(ReadingMode::DualLtr {
            cover_separate: false,
        }));
        let decode_ids: Vec<LoadId> = effects
            .into_iter()
            .filter_map(|e| match e {
                Effect::Decode { id, .. } => Some(id),
                _ => None,
            })
            .collect();
        assert_eq!(decode_ids.len(), 2);
        assert_eq!(
            decode_slot_for_id(&session, decode_ids[0]),
            DecodeTargetSlot::Primary
        );
        assert_eq!(
            decode_slot_for_id(&session, decode_ids[1]),
            DecodeTargetSlot::Secondary
        );
    }

    #[test]
    fn surface_render_key_invalidates_on_anim_frame_seq_and_preserves_static_equality() {
        let base = SurfaceRenderKey::new(
            LoadId::new(1),
            None,
            1,
            ImageTransform::new(),
            ReadingMode::Single,
            1.0,
            0.0,
            0.0,
            1200,
            800,
            ResampleFilterKind::Lanczos3,
            false,
            false,
            0x202020,
            true,
        );
        let same = SurfaceRenderKey::new(
            LoadId::new(1),
            None,
            1,
            ImageTransform::new(),
            ReadingMode::Single,
            1.0,
            0.0,
            0.0,
            1200,
            800,
            ResampleFilterKind::Lanczos3,
            false,
            false,
            0x202020,
            true,
        );
        let next_anim = SurfaceRenderKey::new(
            LoadId::new(1),
            None,
            2,
            ImageTransform::new(),
            ReadingMode::Single,
            1.0,
            0.0,
            0.0,
            1200,
            800,
            ResampleFilterKind::Lanczos3,
            false,
            false,
            0x202020,
            true,
        );
        let light_theme = SurfaceRenderKey::new(
            LoadId::new(1),
            None,
            1,
            ImageTransform::new(),
            ReadingMode::Single,
            1.0,
            0.0,
            0.0,
            1200,
            800,
            ResampleFilterKind::Lanczos3,
            false,
            false,
            0xf3f4f6,
            true,
        );
        assert_eq!(base, same);
        assert_ne!(base, next_anim);
        assert_ne!(base, light_theme);
    }

    fn test_update_info() -> UpdateInfo {
        UpdateInfo {
            version: "0.1.4".to_owned(),
            channel: rv_core::UpdateChannel::Stable,
            release_notes_url: "https://example.invalid/releases/v0.1.4".to_owned(),
            assets: std::collections::BTreeMap::new(),
            notes: None,
        }
    }

    #[test]
    fn exit_auto_apply_gate_blocks_quit_hook_retry_after_false_or_error() {
        for outcome in [Ok(false), Err("installer failed".to_owned())] {
            let gate = ExitAutoApplyGate::new();
            let ready = Mutex::new(Some(test_update_info()));
            let calls = std::sync::atomic::AtomicUsize::new(0);

            let (info, result) = attempt_exit_auto_apply(&gate, &ready, |_| {
                calls.fetch_add(1, Ordering::SeqCst);
                outcome.clone()
            })
            .expect("first ExitApp attempt must be allowed");
            assert_eq!(result, outcome);
            if result != Ok(true) {
                *ready.lock().expect("ready update slot") = Some(info);
            }

            let second = attempt_exit_auto_apply(&gate, &ready, |_| {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(true)
            });
            assert!(
                second.is_none(),
                "quit hook must not retry the same exit cycle"
            );
            assert_eq!(calls.load(Ordering::SeqCst), 1);
        }
    }
}
