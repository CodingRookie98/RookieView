// SPDX-License-Identifier: GPL-3.0-only
//! Lazy [`ThumbnailPool`] adapter injected into the viewer shell.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use rv_app::platform::display_icc::MonitorIccProfile;
use rv_app::platform::raw_host::{
    MAX_RAW_FILE_BYTES, map_host_error, read_bounded_raw_file, rgba_response_to_decoded_image,
};
use rv_codec_host::{CodecHostClient, HostRequest, RequestKind, ResponseStatus};
use rv_core::{ColorManagementMode, DecodedImage, FormatKind, ImageError};
use rv_image::DecodeLimits;
use rv_image::color::{ColorTransformOutcome, apply_color_management_rgba8};
use rv_image::thumbnail::{
    DEFAULT_THUMBNAIL_BUDGET_BYTES, DEFAULT_THUMBNAIL_SLOT_HEIGHT, DEFAULT_THUMBNAIL_SLOT_WIDTH,
    ThumbnailLookup, ThumbnailPool,
};
use rv_ui::shell::{ThumbnailFrame, ThumbnailOutcome, ThumbnailProvider};

/// Serializes out-of-process RAW thumbnail extraction so concurrent thumbnail worker threads
/// never spawn competing `rv-codec-host` processes.
static RAW_THUMB_MUTEX: Mutex<()> = Mutex::new(());

/// Lazily constructs the bounded thumbnail pool on the first filmstrip request.
pub(crate) struct LazyAppThumbnailPool {
    pool: OnceLock<Arc<ThumbnailPool>>,
    raw_client: CodecHostClient,
    color_source: Option<ThumbnailColorSource>,
    color_cache: Mutex<HashMap<ThumbnailColorCacheKey, Arc<[u8]>>>,
}

/// Color-management inputs consulted when serving a filmstrip thumbnail.
#[derive(Debug, Clone)]
pub(crate) struct ThumbnailColorContext {
    pub(crate) mode: ColorManagementMode,
    pub(crate) monitor_icc: MonitorIccProfile,
}

pub(crate) type ThumbnailColorSource = Arc<dyn Fn() -> ThumbnailColorContext + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ThumbnailColorCacheKey {
    path: PathBuf,
    raw_ptr: usize,
    mode: ColorManagementMode,
    monitor_icc: Option<Arc<[u8]>>,
    source_fingerprint: String,
}

impl LazyAppThumbnailPool {
    pub(crate) fn new() -> Self {
        Self::with_raw_client(CodecHostClient::default())
    }

    pub(crate) fn with_raw_client(raw_client: CodecHostClient) -> Self {
        Self::with_raw_client_and_color_source(raw_client, None)
    }

    pub(crate) fn new_with_color_source(color_source: ThumbnailColorSource) -> Self {
        Self::with_raw_client_and_color_source(CodecHostClient::default(), Some(color_source))
    }

    fn with_raw_client_and_color_source(
        raw_client: CodecHostClient,
        color_source: Option<ThumbnailColorSource>,
    ) -> Self {
        Self {
            pool: OnceLock::new(),
            raw_client,
            color_source,
            color_cache: Mutex::new(HashMap::new()),
        }
    }

    fn get_or_init(&self) -> &Arc<ThumbnailPool> {
        self.pool.get_or_init(|| {
            let client = self.raw_client.clone();
            Arc::new(
                ThumbnailPool::with_options(
                    DEFAULT_THUMBNAIL_BUDGET_BYTES,
                    DEFAULT_THUMBNAIL_SLOT_WIDTH,
                    DEFAULT_THUMBNAIL_SLOT_HEIGHT,
                    DecodeLimits::THUMBNAIL,
                    Some(Arc::new(lower_current_thread_priority)),
                )
                .with_raw_thumbnail_decoder(Arc::new(move |path, limits| {
                    decode_raw_thumbnail(&client, path, limits)
                })),
            )
        })
    }

    #[cfg(test)]
    fn is_initialized(&self) -> bool {
        self.pool.get().is_some()
    }

    fn color_managed_frame(
        &self,
        path: &Path,
        thumbnail: &rv_image::thumbnail::ThumbnailImage,
    ) -> ThumbnailFrame {
        let raw_frame = || ThumbnailFrame {
            width: thumbnail.width,
            height: thumbnail.height,
            rgba8: Arc::clone(&thumbnail.rgba8),
        };
        let Some(source) = &self.color_source else {
            return raw_frame();
        };
        let context = source();
        if context.mode == ColorManagementMode::Off {
            return raw_frame();
        }
        // Monitor without a valid ICC falls back to sRGB inside the color engine.
        let monitor_bytes = if context.mode == ColorManagementMode::Monitor {
            context.monitor_icc.profile_bytes()
        } else {
            None
        };
        let source_fingerprint = format!(
            "{:?}:{:?}:{}:{}",
            thumbnail.color.primaries,
            thumbnail.color.transfer,
            thumbnail
                .color
                .icc_profile
                .as_ref()
                .map_or(0, |icc| icc.len()),
            thumbnail
                .color
                .icc_description
                .as_deref()
                .unwrap_or_default()
        );
        let key = ThumbnailColorCacheKey {
            path: path.to_path_buf(),
            raw_ptr: Arc::as_ptr(&thumbnail.rgba8) as *const u8 as usize,
            mode: context.mode,
            monitor_icc: monitor_bytes.clone(),
            source_fingerprint,
        };
        if let Ok(cache) = self.color_cache.lock()
            && let Some(cached) = cache.get(&key)
        {
            return ThumbnailFrame {
                width: thumbnail.width,
                height: thumbnail.height,
                rgba8: Arc::clone(cached),
            };
        }
        let mut pixels = thumbnail.rgba8.to_vec();
        let report = apply_color_management_rgba8(
            &mut pixels,
            &thumbnail.color,
            context.mode,
            monitor_bytes.as_deref(),
        );
        if matches!(
            report.outcome,
            ColorTransformOutcome::BypassedOff
                | ColorTransformOutcome::UnchangedSrgb
                | ColorTransformOutcome::FallbackSrgb
        ) {
            return raw_frame();
        }
        let rgba8: Arc<[u8]> = Arc::from(pixels);
        if let Ok(mut cache) = self.color_cache.lock() {
            if cache.len() >= 512 {
                cache.clear();
            }
            cache.insert(key, Arc::clone(&rgba8));
        }
        ThumbnailFrame {
            width: thumbnail.width,
            height: thumbnail.height,
            rgba8,
        }
    }
}

fn decode_raw_thumbnail(
    client: &CodecHostClient,
    path: &Path,
    limits: DecodeLimits,
) -> Result<DecodedImage, ImageError> {
    let bytes = read_bounded_raw_file(path, MAX_RAW_FILE_BYTES)?;
    if bytes.is_empty() {
        return Err(ImageError::Decode("empty image data".to_owned()));
    }
    let req = HostRequest {
        kind: RequestKind::DecodeThumb,
        max_dim: limits.max_dimension,
        max_pixels: limits.max_pixels,
        max_alloc_bytes: limits.max_decode_alloc,
        payload: bytes,
    };
    let resp = {
        let _guard = RAW_THUMB_MUTEX
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        client.execute(&req).map_err(map_host_error)?
    };
    match resp.status {
        ResponseStatus::OkJpegThumb => {
            rv_image::decode_bytes_with_limits(&resp.data, Some(FormatKind::Jpeg), limits)
        }
        ResponseStatus::OkRgba => rgba_response_to_decoded_image(resp),
        other => Err(ImageError::Decode(format!(
            "unexpected RAW thumbnail response status: {other:?}"
        ))),
    }
}

#[cfg(windows)]
fn lower_current_thread_priority() {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    // SAFETY: GetCurrentThread returns a pseudo-handle valid for the calling thread.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

#[cfg(not(windows))]
fn lower_current_thread_priority() {}

impl Default for LazyAppThumbnailPool {
    fn default() -> Self {
        Self::new()
    }
}

impl ThumbnailProvider for LazyAppThumbnailPool {
    fn request_window(&self, generation: u64, paths: Vec<PathBuf>) {
        self.get_or_init().request_window(generation, paths);
    }

    fn get_if_ready(&self, path: &Path) -> Option<ThumbnailFrame> {
        let pool = self.pool.get()?;
        let thumbnail = pool.get_if_ready(path)?;
        Some(self.color_managed_frame(path, &thumbnail))
    }

    fn get_outcome(&self, path: &Path) -> ThumbnailOutcome {
        let Some(pool) = self.pool.get() else {
            return ThumbnailOutcome::Pending;
        };
        match pool.get_outcome(path) {
            ThumbnailLookup::Pending => ThumbnailOutcome::Pending,
            ThumbnailLookup::Ready(thumbnail) => {
                ThumbnailOutcome::Ready(self.color_managed_frame(path, &thumbnail))
            }
            ThumbnailLookup::Failed => ThumbnailOutcome::Failed,
        }
    }

    fn cancel_older_than(&self, generation: u64) {
        if let Some(pool) = self.pool.get() {
            pool.cancel_older_than(generation);
        }
    }

    fn trim_to(&self, max_bytes: usize) {
        if let Some(pool) = self.pool.get() {
            pool.trim_to(max_bytes);
        }
        if let Ok(mut cache) = self.color_cache.lock() {
            cache.clear();
        }
    }
}

#[cfg(test)]
#[path = "thumbnail_provider_tests.rs"]
mod tests;
