// SPDX-License-Identifier: GPL-3.0-only
//! Shell configuration and helper types extracted from `shell_effects.rs`.

use super::super::PlatformOps;
use super::*;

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

/// Claims the exit auto-apply gate only when a ready update exists, consumes it, and runs `apply`
/// at most once. A missing or poisoned ready slot leaves the gate unclaimed.
pub fn attempt_exit_auto_apply(
    gate: &ExitAutoApplyGate,
    ready_update: &Mutex<Option<UpdateInfo>>,
    apply: impl FnOnce(&UpdateInfo) -> Result<bool, String>,
) -> Option<(UpdateInfo, Result<bool, String>)> {
    let info = {
        let mut guard = ready_update.lock().ok()?;
        guard.as_ref()?;
        if !gate.try_claim() {
            return None;
        }
        guard.take()?
    };
    let result = apply(&info);
    Some((info, result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rv_core::UpdateChannel;
    use std::collections::BTreeMap;

    fn test_update_info() -> UpdateInfo {
        UpdateInfo {
            version: "0.1.4".to_owned(),
            channel: UpdateChannel::Stable,
            release_notes_url: "https://example.invalid/releases/v0.1.4".to_owned(),
            assets: BTreeMap::new(),
            notes: None,
        }
    }

    #[test]
    fn exit_auto_apply_does_not_claim_gate_when_ready_update_is_none() {
        let gate = ExitAutoApplyGate::new();
        let ready = Mutex::new(None);
        let mut calls = 0;

        let first = attempt_exit_auto_apply(&gate, &ready, |_| {
            calls += 1;
            Ok(true)
        });
        assert!(first.is_none());

        *ready.lock().expect("ready update lock") = Some(test_update_info());
        let (info, result) = attempt_exit_auto_apply(&gate, &ready, |_| {
            calls += 1;
            Ok(true)
        })
        .expect("gate must remain unclaimed while the ready slot is None");
        assert_eq!(info.version, "0.1.4");
        assert_eq!(result, Ok(true));
        assert_eq!(calls, 1);

        let third = attempt_exit_auto_apply(&gate, &ready, |_| {
            calls += 1;
            Ok(true)
        });
        assert!(
            third.is_none(),
            "gate is consumed after one successful claim"
        );
        assert_eq!(calls, 1);
    }

    #[test]
    fn exit_auto_apply_does_not_claim_gate_when_ready_update_is_poisoned() {
        let gate = ExitAutoApplyGate::new();
        let ready = Mutex::new(Some(test_update_info()));
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = ready.lock().expect("ready update lock");
            panic!("simulate poisoned ready update slot");
        }));

        let result = attempt_exit_auto_apply(&gate, &ready, |_| Ok(true));
        assert!(result.is_none());
        assert!(
            gate.try_claim(),
            "poisoned ready update slot must not consume exit gate"
        );
    }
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

/// Decoded thumbnail frame cached for the file-navigator filmstrip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThumbnailFrame {
    /// Thumbnail width in pixels.
    pub width: u32,
    /// Thumbnail height in pixels.
    pub height: u32,
    /// Tightly packed, non-premultiplied RGBA8 pixels in row-major order.
    pub rgba8: Arc<[u8]>,
}

impl ThumbnailFrame {
    /// Whether the frame has non-zero dimensions and a matching tightly packed RGBA8 length.
    pub fn is_valid(&self) -> bool {
        if self.width == 0 || self.height == 0 {
            return false;
        }
        let Some(expected) = u64::from(self.width)
            .checked_mul(u64::from(self.height))
            .and_then(|pixels| pixels.checked_mul(4))
            .and_then(|bytes| usize::try_from(bytes).ok())
        else {
            return false;
        };
        self.rgba8.len() == expected
    }
}

/// Result of querying the thumbnail provider for one filmstrip tile.
#[derive(Debug, Clone)]
pub enum ThumbnailOutcome {
    /// The thumbnail is not ready yet.
    Pending,
    /// A thumbnail frame is available for the path.
    Ready(ThumbnailFrame),
    /// Thumbnail decoding failed and the file stamp is unchanged.
    Failed,
}

/// Bounded background thumbnail cache port injected by `rv-app` (E-4 wires `ThumbnailPool`).
pub trait ThumbnailProvider: Send + Sync {
    /// Enqueue thumbnails for the current visible window under `generation`.
    fn request_window(&self, generation: u64, paths: Vec<PathBuf>);
    /// Return a cached thumbnail frame if already decoded for `path`.
    fn get_if_ready(&self, path: &Path) -> Option<ThumbnailFrame>;
    /// Return the thumbnail outcome, including explicit decode failures when available.
    fn get_outcome(&self, path: &Path) -> ThumbnailOutcome {
        match self.get_if_ready(path) {
            Some(frame) => ThumbnailOutcome::Ready(frame),
            None => ThumbnailOutcome::Pending,
        }
    }
    /// Discard queued work older than `generation`.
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
    pub thumbnail_pool: Option<Arc<dyn ThumbnailProvider>>,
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
    pub platform_ops: PlatformOps,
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
            thumbnail_pool: None,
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
            platform_ops: PlatformOps::default(),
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
