// SPDX-License-Identifier: GPL-3.0-only
//! Test-only module: lazy thumbnail pool, monitor color source and cache tests.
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

#[test]
fn rgba16f_thumbnail_color_modes_match_cpu_fallback() {
    use rv_core::{ColorInfo, ColorPrimaries, TransferFunction};
    let adobe_icc = moxcms::ColorProfile::new_adobe_rgb()
        .encode()
        .unwrap_or_else(|error| panic!("encode Adobe RGB ICC: {error}"));
    let temp_icc = std::env::temp_dir().join(format!(
        "rv_app_hdr_thumb_adobe_{}_{}.icc",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    std::fs::write(&temp_icc, &adobe_icc)
        .unwrap_or_else(|error| panic!("write Adobe ICC: {error}"));
    let monitor_profile = MonitorIccProfile::load_file(&temp_icc);
    assert!(monitor_profile.available());

    let half = |value: f32| rv_image::color::f32_to_f16(value);
    let source_color = ColorInfo {
        primaries: ColorPrimaries::DisplayP3,
        transfer: TransferFunction::Linear,
        is_hdr: false,
        ..ColorInfo::srgb()
    };
    let hdr = DecodedImage::from_rgba16f(
        1,
        1,
        vec![half(0.2), half(0.8), half(0.1), half(1.0)],
        FormatKind::Hdr,
    )
    .with_color(source_color);
    let effective = rv_image::color::srgb_encoded_fallback_color_info(&hdr.color);
    let raw = hdr.to_rgba8_sdr().into_owned();
    let thumbnail = rv_image::thumbnail::ThumbnailImage {
        width: 1,
        height: 1,
        rgba8: Arc::from(raw.clone()),
        color: effective.clone(),
    };
    let path = Path::new("rgba16f-wide.png");
    let expected = |mode: ColorManagementMode, monitor: Option<&[u8]>| {
        let mut pixels = raw.clone();
        if mode != ColorManagementMode::Off {
            let report = apply_color_management_rgba8(&mut pixels, &effective, mode, monitor);
            let _ = report;
        }
        pixels
    };

    let off_provider =
        LazyAppThumbnailPool::new_with_color_source(Arc::new(|| ThumbnailColorContext {
            mode: ColorManagementMode::Off,
            monitor_icc: MonitorIccProfile::unavailable(
                rv_app::platform::display_icc::MonitorIccState::Missing,
            ),
        }));
    let off_frame = off_provider.color_managed_frame(path, &thumbnail);
    assert_eq!(
        off_frame.rgba8.as_ref(),
        expected(ColorManagementMode::Off, None).as_slice()
    );
    assert_eq!(off_frame.rgba8.as_ref(), raw.as_slice());

    let srgb_provider =
        LazyAppThumbnailPool::new_with_color_source(Arc::new(|| ThumbnailColorContext {
            mode: ColorManagementMode::Srgb,
            monitor_icc: MonitorIccProfile::unavailable(
                rv_app::platform::display_icc::MonitorIccState::Missing,
            ),
        }));
    let srgb_frame = srgb_provider.color_managed_frame(path, &thumbnail);
    let srgb_expected = expected(ColorManagementMode::Srgb, None);
    assert_eq!(srgb_frame.rgba8.as_ref(), srgb_expected.as_slice());
    assert_ne!(srgb_frame.rgba8.as_ref(), raw.as_slice());

    let monitor_provider =
        LazyAppThumbnailPool::new_with_color_source(Arc::new(move || ThumbnailColorContext {
            mode: ColorManagementMode::Monitor,
            monitor_icc: monitor_profile.clone(),
        }));
    let monitor_frame = monitor_provider.color_managed_frame(path, &thumbnail);
    let monitor_expected = expected(ColorManagementMode::Monitor, Some(&adobe_icc));
    assert_eq!(monitor_frame.rgba8.as_ref(), monitor_expected.as_slice());
    assert_ne!(monitor_frame.rgba8.as_ref(), srgb_frame.rgba8.as_ref());
    assert_ne!(monitor_frame.rgba8.as_ref(), raw.as_slice());

    let fallback_provider =
        LazyAppThumbnailPool::new_with_color_source(Arc::new(|| ThumbnailColorContext {
            mode: ColorManagementMode::Monitor,
            monitor_icc: MonitorIccProfile::unavailable(
                rv_app::platform::display_icc::MonitorIccState::Missing,
            ),
        }));
    let fallback_frame = fallback_provider.color_managed_frame(path, &thumbnail);
    assert_eq!(
        fallback_frame.rgba8.as_ref(),
        expected(ColorManagementMode::Monitor, None).as_slice()
    );
    assert_eq!(fallback_frame.rgba8.as_ref(), srgb_frame.rgba8.as_ref());
    let _ = std::fs::remove_file(&temp_icc);
}
