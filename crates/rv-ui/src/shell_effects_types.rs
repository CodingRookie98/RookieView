// SPDX-License-Identifier: GPL-3.0-only
//! Shell configuration, deep seam traits/bundles, and helper types for `rv-ui`.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;

use gpui::{App, Window};
use rv_core::ports::{AnimationOpener, MetadataExtractor};
use rv_core::{
    ActiveHdrPipeline, AnimatedImageStream, AppConfig, ArchiveListing, BookmarkEntry,
    ColorChannelView, ColorEffect, ColorInfo, ColorManagementMode, DecodedImage, DeleteFileError,
    DeleteMode, DocumentList, FormatKind, HdrOutputMode, ImageDecoder, ImageError, ImageFilterKind,
    ImageTransform, LoadId, ReadingMode, ResampleFilterKind, ToneMapOperator, TransparencyBgMode,
    UpdateCheckOutcome, UpdateInfo, UpdateNotes, WhatsNewPresentation,
};

use super::super::MoveFileFailure;
use crate::presenter::{SurfaceRenderEffects, ViewportSurfaceProvider};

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

/// Handle returned by [`UpdateService::start_download`] to observe progress and cancel.
pub struct UpdateDownloadHandle {
    pub events: Receiver<UpdateDownloadEvent>,
    pub cancel: Arc<AtomicBool>,
}

/// Update lifecycle seam implemented by the composition root (`rv-app`).
///
/// The adapter owns the verified-update slot and the one-shot exit auto-apply gate, so `rv-ui`
/// only orchestrates user-visible update state and never touches those synchronization primitives.
pub trait UpdateService: Send + Sync {
    /// Run one update check (network or cooldown-gated) and return its projected outcome.
    fn check_updates(&self, config: &AppConfig, manual: bool) -> UpdateCheckOutcome;
    /// Start a verified background download for `info`.
    fn start_download(
        &self,
        config: &AppConfig,
        info: &UpdateInfo,
    ) -> Result<UpdateDownloadHandle, String>;
    /// Whether in-app verified downloads are supported on this installation.
    fn can_start_download(&self) -> bool {
        true
    }
    /// Apply a verified update; `Ok(true)` means the shell should close so the helper can run.
    fn apply_update(&self, config: &AppConfig, info: &UpdateInfo) -> Result<bool, String>;
    /// Restart the application; `Ok(true)` means the shell should close.
    fn restart_app(&self, config: &AppConfig) -> Result<bool, String>;
    /// Whether this installation permits automatic update application on exit.
    fn can_auto_apply_on_exit(&self) -> bool;
    /// Attempt the one-shot auto-apply when no update was explicitly applied this cycle.
    fn try_auto_apply_on_exit(&self, config: &AppConfig) -> Option<Result<bool, String>>;
    /// Stage or clear the verified update that exit auto-apply may consume.
    fn set_verified_update(&self, _info: Option<UpdateInfo>) {}
    /// Hand the optional startup update-check result channel to the shell exactly once.
    fn take_initial_check_rx(&self) -> Option<Receiver<UpdateCheckOutcome>> {
        None
    }
}

/// OS/persistence seam implemented by the composition root (`rv-app`).
pub trait HostPlatform: Send + Sync {
    /// Persist application configuration.
    fn persist_config(&self, config: &AppConfig);
    /// Persist bookmarks.
    fn persist_bookmarks(&self, bookmarks: &[BookmarkEntry]);
    /// Delete one file using the requested trash/permanent mode.
    fn delete_file(&self, path: &Path, mode: DeleteMode) -> Result<(), DeleteFileError>;
    /// Copy `src` into `dest_dir`, creating the destination folder when needed.
    fn copy_file(&self, src: &Path, dest_dir: &Path) -> std::io::Result<PathBuf>;
    /// Move `src` into `dest_dir` without overwriting an existing target.
    fn move_file(&self, src: &Path, dest_dir: &Path) -> Result<PathBuf, MoveFileFailure>;
    /// Find the next or previous sibling folder containing images.
    fn find_sibling_folder(&self, path: &Path, next: bool) -> Option<PathBuf>;
    /// Open the application logs directory in the OS file manager.
    fn open_logs_dir(&self);
    /// Reveal a path in the OS file manager.
    fn reveal_in_file_manager(&self, path: &Path);
    /// Open a file path or URL through the OS shell association.
    fn open_external_target(&self, target: &str);
    /// Open a directory in the OS file manager.
    fn open_directory(&self, path: &Path);
    /// Copy an RGBA8 image to the OS clipboard as PNG (plus CF_DIB on Windows).
    fn copy_image_to_clipboard(
        &self,
        _width: u32,
        _height: u32,
        _rgba8: &[u8],
    ) -> Result<(), String> {
        Err("clipboard image service unavailable".to_owned())
    }
    /// Rename `src` to a new bare file name inside the same parent directory.
    fn rename_file(&self, _src: &Path, _new_name: &str) -> Result<PathBuf, String> {
        Err("rename service unavailable".to_owned())
    }
    /// Launch the configured external editor directly with `image_path` as one argument.
    fn launch_external_editor(&self, _editor: &Path, _image_path: &Path) -> Result<(), String> {
        Err("external editor service unavailable".to_owned())
    }
    /// Encode and atomically save an RGBA8 image (PNG/JPEG/BMP/WebP/TIFF by extension).
    fn save_image_rgba8(
        &self,
        _path: &Path,
        _width: u32,
        _height: u32,
        _rgba8: &[u8],
    ) -> Result<(), String> {
        Err("image save service unavailable".to_owned())
    }
    /// Toggle always-on-top for the window.
    fn set_always_on_top(&self, window: &mut Window, on_top: bool);
    /// Toggle window maximize/restore.
    fn toggle_maximize(&self, window: &mut Window);
    /// Spawn a new viewer window, optionally focused on `path`.
    fn spawn_window(&self, path: Option<PathBuf>, cx: &mut App);
    /// Export a sanitized local diagnostics `.zip` archive and return its path.
    fn export_diagnostics_bundle(
        &self,
        _config: &AppConfig,
        _gpu_backend: &str,
    ) -> Result<PathBuf, String> {
        Err("diagnostics export unavailable".to_owned())
    }

    /// Validated active-monitor ICC profile bytes used by `ColorManagementMode::Monitor`.
    fn monitor_icc_profile(&self) -> Option<Arc<[u8]>> {
        None
    }

    /// Apply SDR color management in-place (provided by the composition root via moxcms).
    fn apply_color_management_rgba8(
        &self,
        _pixels: &mut [u8],
        _color: &ColorInfo,
        _mode: ColorManagementMode,
        _monitor_icc: Option<&[u8]>,
    ) {
    }
}

/// Default headless host platform used by tests and minimal configurations.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopHostPlatform;

impl HostPlatform for NoopHostPlatform {
    fn persist_config(&self, _config: &AppConfig) {}

    fn persist_bookmarks(&self, _bookmarks: &[BookmarkEntry]) {}

    fn delete_file(&self, _path: &Path, _mode: DeleteMode) -> Result<(), DeleteFileError> {
        Err(DeleteFileError::Io {
            kind: std::io::ErrorKind::Unsupported,
            message: "delete service unavailable".to_owned(),
        })
    }

    fn copy_file(&self, _src: &Path, _dest_dir: &Path) -> std::io::Result<PathBuf> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "platform file service unavailable",
        ))
    }

    fn move_file(&self, _src: &Path, _dest_dir: &Path) -> Result<PathBuf, MoveFileFailure> {
        Err(MoveFileFailure::Failed(
            "platform file service unavailable".to_owned(),
        ))
    }

    fn find_sibling_folder(&self, _path: &Path, _next: bool) -> Option<PathBuf> {
        None
    }

    fn open_logs_dir(&self) {}

    fn reveal_in_file_manager(&self, _path: &Path) {}

    fn open_external_target(&self, _target: &str) {}

    fn open_directory(&self, _path: &Path) {}

    fn set_always_on_top(&self, _window: &mut Window, _on_top: bool) {}

    fn toggle_maximize(&self, window: &mut Window) {
        window.zoom_window();
    }

    fn spawn_window(&self, _path: Option<PathBuf>, _cx: &mut App) {}

    fn export_diagnostics_bundle(
        &self,
        _config: &AppConfig,
        _gpu_backend: &str,
    ) -> Result<PathBuf, String> {
        Err("diagnostics export unavailable".to_owned())
    }
}

/// Object-safe archive runtime port implemented by `rv-app` and injected into `rv-ui`.
///
/// Wave 3B uses this seam to list archives, decode members asynchronously, update the
/// configured external extractor path, and probe external tool status for Settings.
pub trait ArchiveServicePort: Send + Sync {
    /// List an archive (or nested archive chain) and return the normalized listing.
    fn list_archive(
        &self,
        archive_path: &Path,
        format: rv_core::ArchiveFormat,
        nested_chain: &[rv_core::ArchiveEntryId],
        passwords: &[rv_core::ArchivePassword],
        cancel: &AtomicBool,
    ) -> Result<ArchiveListing, ImageError> {
        let _ = (archive_path, format, nested_chain, passwords, cancel);
        Err(ImageError::Unsupported(
            "archive service unavailable".to_owned(),
        ))
    }

    /// Decode one archive member fully in memory under full-size decode limits.
    fn decode_member(
        &self,
        doc: &rv_core::DocumentRef,
        passwords: &[rv_core::ArchivePassword],
        cancel: &AtomicBool,
    ) -> Result<DecodedImage, ImageError> {
        let _ = (doc, passwords, cancel);
        Err(ImageError::Unsupported(
            "archive service unavailable".to_owned(),
        ))
    }

    /// Update the configured external archive tool executable path.
    fn update_external_tool_path(&self, path: Option<PathBuf>) {
        let _ = path;
    }

    /// Probe the discoverable external extractor (7-Zip / UnRAR) status and version.
    fn probe_external_tool(&self) -> Result<ExternalToolStatus, ImageError> {
        Err(ImageError::Unsupported(
            "archive service unavailable".to_owned(),
        ))
    }

    /// Build a document list for a recognized archive target.
    fn open_archive_list(
        &self,
        archive_path: &Path,
        format: rv_core::ArchiveFormat,
        nested_chain: &[rv_core::ArchiveEntryId],
        passwords: &[rv_core::ArchivePassword],
        config: &AppConfig,
        cancel: &AtomicBool,
    ) -> Result<DocumentList, ImageError> {
        let _ = (
            archive_path,
            format,
            nested_chain,
            passwords,
            config,
            cancel,
        );
        Err(ImageError::Unsupported(
            "archive service unavailable".to_owned(),
        ))
    }
}

/// Serializable-friendly external archive tool status displayed by Settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalToolStatus {
    pub flavor: String,
    pub version: String,
    pub path: PathBuf,
}

/// Media decoding/rendering dependency bundle injected by `rv-app`.
pub struct MediaPipelinePorts {
    pub decoder: Arc<dyn ImageDecoder>,
    pub transformer: PixelTransformFn,
    pub prefetch_pool: Option<Arc<dyn NeighborPrefetcher>>,
    pub thumbnail_pool: Option<Arc<dyn ThumbnailProvider>>,
    pub metadata_extractor: Option<Arc<dyn MetadataExtractor>>,
    pub animation_opener: Option<Arc<dyn AnimationOpener>>,
    pub archive: Option<Arc<dyn ArchiveServicePort>>,
}

impl MediaPipelinePorts {
    pub fn with_archive_service(mut self, archive: Arc<dyn ArchiveServicePort>) -> Self {
        self.archive = Some(archive);
        self
    }
}

/// Neighbor image prefetcher port injected by `rv-app`.
pub trait NeighborPrefetcher: Send + Sync {
    /// Enqueue neighbor paths for background decoding at `generation`.
    fn request_neighbors(&self, generation: u64, paths: Vec<PathBuf>);
    /// Take an already-decoded neighbor image if ready.
    fn take_if_ready(&self, path: &Path) -> Option<Arc<DecodedImage>>;
    /// Cancel queued prefetch work older than `generation`.
    fn cancel_older_than(&self, generation: u64);
    /// Drop cached prefetched images and cancel queued/in-flight work on scope changes.
    fn clear(&self) {}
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
    /// Shrink cached thumbnails to at most `max_bytes` of RGBA8 pixels.
    fn trim_to(&self, _max_bytes: usize) {}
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

/// Startup What's New presentation and the release notes injected by `rv-app`.
#[derive(Default)]
pub struct WhatsNewConfig {
    pub presentation: WhatsNewPresentation,
    pub release_notes: Option<UpdateNotes>,
}

/// Dependencies injected into `ViewerShell` from the composition root.
pub struct ShellConfig {
    pub media: MediaPipelinePorts,
    pub host: Arc<dyn HostPlatform>,
    pub update_service: Option<Arc<dyn UpdateService>>,
    pub telemetry: Rc<dyn ShellTelemetry>,
    pub version: &'static str,
    pub prefetched: Option<PrefetchedDecode>,
    pub app_config: AppConfig,
    pub bookmarks: Vec<BookmarkEntry>,
    pub surface_poller: Option<SurfaceProviderPoller>,
    pub whats_new: WhatsNewConfig,
    pub debug_log: bool,
    pub on_first_frame: Option<Rc<dyn Fn()>>,
}

impl ShellConfig {
    /// Construct a minimal [`ShellConfig`] with default app config and no-op host platform.
    pub fn minimal(
        decoder: Arc<dyn ImageDecoder>,
        transformer: PixelTransformFn,
        telemetry: Rc<dyn ShellTelemetry>,
        version: &'static str,
    ) -> Self {
        Self {
            media: MediaPipelinePorts {
                decoder,
                transformer,
                prefetch_pool: None,
                thumbnail_pool: None,
                metadata_extractor: None,
                animation_opener: None,
                archive: None,
            },
            host: Arc::new(NoopHostPlatform),
            update_service: None,
            telemetry,
            version,
            prefetched: None,
            app_config: AppConfig::default(),
            bookmarks: Vec::new(),
            surface_poller: None,
            whats_new: WhatsNewConfig::default(),
            debug_log: false,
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
    effects: SurfaceRenderEffectsKey,
    hdr_output_mode: HdrOutputMode,
    hdr_peak_nits_override: Option<u32>,
    hdr_sdr_white_nits_override_bits: Option<u32>,
    active_hdr_pipeline: ActiveHdrPipeline,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SurfaceRenderEffectsKey {
    image_filter: ImageFilterKind,
    tone_map_operator: ToneMapOperator,
    invert: bool,
    color_effect: ColorEffect,
    brightness_bits: u32,
    contrast_bits: u32,
    saturation_bits: u32,
    gamma_bits: u32,
    exposure_bits: u32,
    color_management_mode: ColorManagementMode,
    monitor_icc: Option<Arc<[u8]>>,
    transparency_bg_mode: TransparencyBgMode,
    channel_view: ColorChannelView,
}

impl From<SurfaceRenderEffects> for SurfaceRenderEffectsKey {
    fn from(effects: SurfaceRenderEffects) -> Self {
        let clamped = effects.adjustments.clamped();
        Self {
            image_filter: effects.image_filter,
            tone_map_operator: effects.tone_map_operator,
            invert: clamped.invert,
            color_effect: clamped.color_effect,
            brightness_bits: clamped.brightness.to_bits(),
            contrast_bits: clamped.contrast.to_bits(),
            saturation_bits: clamped.saturation.to_bits(),
            gamma_bits: clamped.gamma.to_bits(),
            exposure_bits: clamped.exposure_ev.to_bits(),
            color_management_mode: effects.color_management_mode,
            monitor_icc: effects.monitor_icc,
            transparency_bg_mode: effects.transparency_bg_mode,
            channel_view: effects.channel_view,
        }
    }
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
        effects: SurfaceRenderEffects,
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
            effects: effects.into(),
            hdr_output_mode: HdrOutputMode::default(),
            hdr_peak_nits_override: None,
            hdr_sdr_white_nits_override_bits: None,
            active_hdr_pipeline: ActiveHdrPipeline::default(),
        }
    }

    pub(crate) fn with_hdr_state(
        mut self,
        hdr_output_mode: HdrOutputMode,
        hdr_peak_nits_override: Option<u32>,
        hdr_sdr_white_nits_override: Option<f32>,
        active_hdr_pipeline: ActiveHdrPipeline,
    ) -> Self {
        self.hdr_output_mode = hdr_output_mode;
        self.hdr_peak_nits_override = hdr_peak_nits_override;
        self.hdr_sdr_white_nits_override_bits = hdr_sdr_white_nits_override.map(|v| {
            if v.is_nan() {
                f32::NAN.to_bits()
            } else if v == 0.0 {
                0.0_f32.to_bits()
            } else {
                v.to_bits()
            }
        });
        self.active_hdr_pipeline = active_hdr_pipeline;
        self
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
        let decoded = Arc::new(DecodedImage::from_rgba8(
            first_frame.width,
            first_frame.height,
            first_frame.rgba8.to_vec(),
            format,
        ));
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
        self.current_frame = Some(Arc::new(DecodedImage::from_rgba8(
            next.width,
            next.height,
            next.rgba8.to_vec(),
            self.format,
        )));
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
        self.current_frame = Some(Arc::new(DecodedImage::from_rgba8(
            frame.width,
            frame.height,
            frame.rgba8.to_vec(),
            self.format,
        )));
        self.frame_seq = self.frame_seq.wrapping_add(1);
        Some(delay_ms)
    }
}

#[cfg(test)]
mod color_effects_key_tests {
    use super::*;

    #[test]
    fn color_effects_key_includes_mode_and_monitor_icc_identity() {
        let base = SurfaceRenderEffects::default();
        let base_key = SurfaceRenderEffectsKey::from(base.clone());
        assert_eq!(base_key, SurfaceRenderEffectsKey::from(base.clone()));

        let mut srgb = base.clone();
        srgb.color_management_mode = ColorManagementMode::Off;
        let mut monitor = base;
        monitor.color_management_mode = ColorManagementMode::Monitor;
        let monitor_key = SurfaceRenderEffectsKey::from(monitor.clone());
        assert_ne!(base_key, SurfaceRenderEffectsKey::from(srgb));
        assert_ne!(base_key, monitor_key);

        let mut profile_a = monitor.clone();
        profile_a.monitor_icc = Some(Arc::from(vec![1_u8, 2, 3]));
        let profile_a_key = SurfaceRenderEffectsKey::from(profile_a.clone());
        assert_ne!(monitor_key, profile_a_key);

        let mut profile_same_bytes = monitor;
        profile_same_bytes.monitor_icc = Some(Arc::from(vec![1_u8, 2, 3]));
        assert_eq!(
            profile_a_key,
            SurfaceRenderEffectsKey::from(profile_same_bytes)
        );

        let mut profile_b = profile_a;
        profile_b.monitor_icc = Some(Arc::from(vec![9_u8, 8, 7]));
        assert_ne!(profile_a_key, SurfaceRenderEffectsKey::from(profile_b));
    }
}
