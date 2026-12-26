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
mod tests {
    use super::*;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    #[test]
    fn provider_is_lazy_and_defaults_to_64_mib_budget() {
        assert_eq!(DEFAULT_THUMBNAIL_BUDGET_BYTES, 64 * 1024 * 1024);
        let provider = LazyAppThumbnailPool::new();
        assert!(!provider.is_initialized());
        assert!(provider.get_if_ready(Path::new("missing.png")).is_none());
        assert!(!provider.is_initialized());
        provider.cancel_older_than(1);
        assert!(!provider.is_initialized());
    }

    #[test]
    fn request_window_initializes_pool_and_serves_valid_frame() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../rv-image/tests/fixtures/good/png/rgba_3x2.png");
        assert!(fixture.is_file(), "fixture missing: {}", fixture.display());
        let provider = LazyAppThumbnailPool::new();
        assert!(!provider.is_initialized());
        provider.request_window(1, vec![fixture.clone()]);
        assert!(provider.is_initialized());
        let deadline = Instant::now() + Duration::from_secs(5);
        let frame = loop {
            if let Some(frame) = provider.get_if_ready(&fixture) {
                break frame;
            }
            assert!(
                Instant::now() < deadline,
                "thumbnail frame was not ready before timeout"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(frame.is_valid());
        assert_eq!((frame.width, frame.height), (3, 2));
        assert_eq!(frame.rgba8.len(), 3 * 2 * 4);
    }

    #[test]
    fn get_outcome_stays_lazy_when_uninitialized_and_reports_failed_for_missing_file() {
        let provider = LazyAppThumbnailPool::new();
        assert!(!provider.is_initialized());
        assert!(matches!(
            provider.get_outcome(Path::new("missing.png")),
            ThumbnailOutcome::Pending
        ));
        assert!(!provider.is_initialized());

        let dir = std::env::temp_dir().join(format!(
            "rv_app_thumb_outcome_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::create_dir_all(&dir).unwrap_or_else(|error| panic!("create temp dir: {error}"));
        let missing = dir.join("missing.png");
        provider.request_window(1, vec![missing.clone()]);
        assert!(provider.is_initialized());
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match provider.get_outcome(&missing) {
                ThumbnailOutcome::Failed => break,
                other => assert!(
                    Instant::now() < deadline,
                    "expected failed thumbnail outcome, got {other:?}"
                ),
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn served_frame_shares_pool_pixel_allocation_without_copy() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../rv-image/tests/fixtures/good/png/rgba_3x2.png");
        assert!(fixture.is_file(), "fixture missing: {}", fixture.display());
        let provider = LazyAppThumbnailPool::new();
        provider.request_window(1, vec![fixture.clone()]);
        let deadline = Instant::now() + Duration::from_secs(5);
        let frame = loop {
            if let Some(frame) = provider.get_if_ready(&fixture) {
                break frame;
            }
            assert!(
                Instant::now() < deadline,
                "thumbnail frame was not ready before timeout"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        let pool = provider
            .pool
            .get()
            .expect("pool initialized by request_window");
        let thumbnail = pool
            .get_if_ready(&fixture)
            .expect("pool still caches thumbnail");
        assert_eq!(
            frame.rgba8.as_ptr(),
            thumbnail.rgba8.as_ptr(),
            "ThumbnailFrame must share the pool's RGBA8 allocation instead of copying"
        );
        assert_eq!(frame.rgba8.len(), thumbnail.rgba8.len());
    }

    #[test]
    fn trim_to_is_lazy_before_init_and_shrinks_the_initialized_pool() {
        let provider = LazyAppThumbnailPool::new();
        provider.trim_to(0);
        assert!(
            !provider.is_initialized(),
            "trim_to must not initialize the lazy thumbnail pool"
        );

        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../rv-image/tests/fixtures/good/png/rgba_3x2.png");
        assert!(fixture.is_file(), "fixture missing: {}", fixture.display());
        provider.request_window(1, vec![fixture.clone()]);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(pool) = provider.pool.get()
                && pool.cached_count() == 1
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "thumbnail frame was not ready before timeout"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let pool = provider
            .pool
            .get()
            .expect("pool initialized by request_window");
        assert!(pool.cached_bytes() > 0);

        provider.trim_to(0);
        assert_eq!(pool.cached_bytes(), 0);
        assert_eq!(pool.cached_count(), 0);
        assert!(provider.get_if_ready(&fixture).is_none());
    }

    #[test]
    fn raw_thumbnail_decoder_rejects_missing_host_without_panicking() {
        let dir = std::env::temp_dir().join(format!(
            "rv_app_raw_thumb_missing_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        if let Err(err) = std::fs::create_dir_all(&dir) {
            panic!("create temp dir: {err}");
        }
        let dng = dir.join("missing_host.dng");
        if let Err(err) = std::fs::write(&dng, b"II*\x00\x08\x00\x00\x00") {
            panic!("write temp dng: {err}");
        }

        let client = CodecHostClient::new(rv_codec_host::CodecHostConfig {
            host_binary: Some(dir.join("nonexistent-rv-codec-host.exe")),
            ..rv_codec_host::CodecHostConfig::default()
        });
        let err = decode_raw_thumbnail(&client, &dng, DecodeLimits::THUMBNAIL).err();
        assert_eq!(
            err.as_ref().map(ImageError::kind),
            Some(rv_core::ImageErrorKind::RawPluginMissing)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn wait_for_frame(provider: &LazyAppThumbnailPool, path: &Path) -> ThumbnailFrame {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            if let Some(frame) = provider.get_if_ready(path) {
                return frame;
            }
            assert!(
                Instant::now() < deadline,
                "thumbnail frame was not ready before timeout for {}",
                path.display()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn rgba16f_hdr_source_is_served_as_valid_rgba8_thumbnail() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../rv-image/tests/fixtures/good/hdr/rgb6_3x2.hdr");
        assert!(fixture.is_file(), "fixture missing: {}", fixture.display());
        let decoded = rv_image::decode_path(&fixture).expect("T-2 HDR decode must produce Rgba16F");
        assert!(
            decoded.as_rgba16f().is_some(),
            "fixture must exercise the Rgba16F PixelBuffer path"
        );
        let provider = LazyAppThumbnailPool::new();
        provider.request_window(7, vec![fixture.clone()]);
        let frame = wait_for_frame(&provider, &fixture);
        assert!(frame.is_valid());
        assert_eq!((frame.width, frame.height), (3, 2));
    }

    #[test]
    fn monitor_color_mode_transforms_thumbnail_with_monitor_icc_and_caches_it() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../rv-image/tests/fixtures/good/png/rgba_3x2.png");
        assert!(fixture.is_file(), "fixture missing: {}", fixture.display());
        let icc_bytes = moxcms::ColorProfile::new_adobe_rgb()
            .encode()
            .unwrap_or_else(|error| panic!("encode Adobe RGB ICC: {error}"));
        let icc_path = std::env::temp_dir().join(format!(
            "rv_app_thumb_monitor_{}_{}.icc",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        if let Err(error) = std::fs::write(&icc_path, &icc_bytes) {
            panic!("write monitor ICC: {error}");
        }
        let monitor_icc = MonitorIccProfile::load_file(&icc_path);
        assert!(monitor_icc.available());
        let expected_profile = monitor_icc.clone();

        let raw_provider = LazyAppThumbnailPool::new();
        raw_provider.request_window(8, vec![fixture.clone()]);
        let raw_frame = wait_for_frame(&raw_provider, &fixture);

        let provider =
            LazyAppThumbnailPool::new_with_color_source(Arc::new(move || ThumbnailColorContext {
                mode: ColorManagementMode::Monitor,
                monitor_icc: monitor_icc.clone(),
            }));
        provider.request_window(9, vec![fixture.clone()]);
        let frame = wait_for_frame(&provider, &fixture);
        let cached = provider
            .get_if_ready(&fixture)
            .expect("monitor thumbnail remains cached");
        assert_eq!(
            (frame.width, frame.height),
            (raw_frame.width, raw_frame.height)
        );
        assert_ne!(
            frame.rgba8.as_ref(),
            raw_frame.rgba8.as_ref(),
            "Monitor color management must convert the sRGB thumbnail to the monitor profile"
        );
        assert!(
            Arc::ptr_eq(&frame.rgba8, &cached.rgba8),
            "transformed monitor thumbnail must reuse the color cache"
        );
        let mut expected = raw_frame.rgba8.to_vec();
        let report = apply_color_management_rgba8(
            &mut expected,
            &rv_core::ColorInfo::srgb(),
            ColorManagementMode::Monitor,
            expected_profile.bytes(),
        );
        assert_eq!(report.outcome, ColorTransformOutcome::ConvertedMonitor);
        assert_eq!(frame.rgba8.as_ref(), expected.as_slice());
        let _ = std::fs::remove_file(&icc_path);
    }

    #[test]
    fn real_source_color_info_drives_srgb_monitor_and_unavailable_fallback_thumbnails() {
        use rv_core::ColorInfo;
        use rv_core::ColorPrimaries;
        use rv_core::TransferFunction;
        let p3_icc = moxcms::ColorProfile::new_display_p3()
            .encode()
            .unwrap_or_else(|error| panic!("encode P3 ICC: {error}"));
        let source_color = ColorInfo {
            primaries: ColorPrimaries::DisplayP3,
            transfer: TransferFunction::Srgb,
            icc_profile: Some(Arc::from(p3_icc)),
            icc_description: Some("Display P3".to_owned()),
            ..ColorInfo::srgb()
        };
        let raw = vec![180, 120, 60, 255];
        let thumbnail = rv_image::thumbnail::ThumbnailImage {
            width: 1,
            height: 1,
            rgba8: Arc::from(raw.clone()),
            color: source_color.clone(),
        };
        let adobe_icc = moxcms::ColorProfile::new_adobe_rgb()
            .encode()
            .unwrap_or_else(|error| panic!("encode Adobe RGB ICC: {error}"));
        let adapter_icc = std::env::temp_dir().join(format!(
            "rv_app_thumb_adapter_{}_{}.icc",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        if let Err(error) = std::fs::write(&adapter_icc, &adobe_icc) {
            panic!("write adapter ICC: {error}");
        }
        let monitor_profile = MonitorIccProfile::load_file(&adapter_icc);
        assert!(monitor_profile.available());
        let path = Path::new("color-thumb.png");
        let expected = |mode, monitor: Option<&[u8]>| {
            let mut pixels = raw.clone();
            let report = apply_color_management_rgba8(&mut pixels, &source_color, mode, monitor);
            (pixels, report)
        };

        let srgb_provider =
            LazyAppThumbnailPool::new_with_color_source(Arc::new(|| ThumbnailColorContext {
                mode: ColorManagementMode::Srgb,
                monitor_icc: MonitorIccProfile::unavailable(
                    rv_app::platform::display_icc::MonitorIccState::Unsupported,
                ),
            }));
        let srgb_frame = srgb_provider.color_managed_frame(path, &thumbnail);
        let (srgb_expected, srgb_report) = expected(ColorManagementMode::Srgb, None);
        assert_eq!(srgb_report.outcome, ColorTransformOutcome::ConvertedSrgb);
        assert_eq!(srgb_frame.rgba8.as_ref(), srgb_expected.as_slice());
        assert_ne!(
            srgb_frame.rgba8.as_ref(),
            raw.as_slice(),
            "P3 -> sRGB must change wide-gamut samples"
        );

        let monitor_provider =
            LazyAppThumbnailPool::new_with_color_source(Arc::new(move || ThumbnailColorContext {
                mode: ColorManagementMode::Monitor,
                monitor_icc: monitor_profile.clone(),
            }));
        let monitor_frame = monitor_provider.color_managed_frame(path, &thumbnail);
        let (monitor_expected, monitor_report) =
            expected(ColorManagementMode::Monitor, Some(&adobe_icc));
        assert_eq!(
            monitor_report.outcome,
            ColorTransformOutcome::ConvertedMonitor
        );
        assert_eq!(monitor_frame.rgba8.as_ref(), monitor_expected.as_slice());
        assert_ne!(monitor_frame.rgba8.as_ref(), srgb_frame.rgba8.as_ref());
        assert_eq!(
            monitor_frame.rgba8.as_ref(),
            monitor_provider
                .color_managed_frame(path, &thumbnail)
                .rgba8
                .as_ref()
        );

        let unavailable_provider =
            LazyAppThumbnailPool::new_with_color_source(Arc::new(|| ThumbnailColorContext {
                mode: ColorManagementMode::Monitor,
                monitor_icc: MonitorIccProfile::unavailable(
                    rv_app::platform::display_icc::MonitorIccState::Missing,
                ),
            }));
        let fallback_frame = unavailable_provider.color_managed_frame(path, &thumbnail);
        let (fallback_expected, fallback_report) = expected(ColorManagementMode::Monitor, None);
        assert_eq!(
            fallback_report.outcome,
            ColorTransformOutcome::MonitorFallbackSrgb
        );
        assert_eq!(fallback_frame.rgba8.as_ref(), fallback_expected.as_slice());
        assert_eq!(fallback_frame.rgba8.as_ref(), srgb_frame.rgba8.as_ref());
        assert_ne!(fallback_frame.rgba8.as_ref(), raw.as_slice());

        let off_provider =
            LazyAppThumbnailPool::new_with_color_source(Arc::new(|| ThumbnailColorContext {
                mode: ColorManagementMode::Off,
                monitor_icc: monitor_profile_dummy(),
            }));
        let off_frame = off_provider.color_managed_frame(path, &thumbnail);
        assert_eq!(off_frame.rgba8.as_ref(), raw.as_slice());
        let _ = std::fs::remove_file(&adapter_icc);
    }

    fn monitor_profile_dummy() -> MonitorIccProfile {
        MonitorIccProfile::unavailable(rv_app::platform::display_icc::MonitorIccState::Missing)
    }
}
