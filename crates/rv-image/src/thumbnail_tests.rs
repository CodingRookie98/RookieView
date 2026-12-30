// SPDX-License-Identifier: GPL-3.0-only
//! Test-only module: bounded thumbnail pool, cache and ColorInfo carry contracts.
use super::*;
use std::fs;
use std::io::Cursor;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "rookieview-thumbnail-pool-{label}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create thumbnail test temp dir");
        Self { path }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn write_png(path: &Path, width: u32, height: u32, color: [u8; 4]) {
    let image = RgbaImage::from_pixel(width, height, Rgba(color));
    let mut bytes = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(image)
        .write_to(&mut bytes, ImageFormat::Png)
        .expect("encode thumbnail test png");
    fs::write(path, bytes.into_inner()).expect("write thumbnail test png");
}

fn wait_for_ready(pool: &ThumbnailPool, path: &Path) -> Arc<ThumbnailImage> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(thumbnail) = pool.get_if_ready(path) {
            return thumbnail;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn trim_to_bounds_cached_bytes_and_keeps_pool_decoding_new_requests() {
    let dir = TempDir::new("trim");
    let paths: Vec<PathBuf> = (0..4)
        .map(|idx| {
            let path = dir.path(&format!("trim-{idx}.png"));
            write_png(&path, 160, 120, [idx as u8 * 30, 60, 90, 255]);
            path
        })
        .collect();
    let pool = ThumbnailPool::new(1024 * 1024);
    pool.request_window(1, paths.clone());
    for path in &paths {
        let thumbnail = wait_for_ready(&pool, path);
        assert_eq!((thumbnail.width, thumbnail.height), (160, 120));
    }
    let per_thumb = 160 * 120 * 4;
    assert_eq!(pool.cached_count(), 4);
    assert_eq!(pool.cached_bytes(), per_thumb * 4);

    let hottest = &paths[0];
    assert!(pool.get_if_ready(hottest).is_some());
    pool.trim_to(per_thumb * 2);
    assert!(pool.cached_bytes() <= per_thumb * 2);
    assert_eq!(pool.cached_count(), 2);
    assert!(
        pool.get_if_ready(hottest).is_some(),
        "most recently used thumbnail survives trim"
    );

    let fresh = dir.path("trim-fresh.png");
    write_png(&fresh, 160, 120, [200, 100, 50, 255]);
    pool.request_window(2, vec![fresh.clone()]);
    let decoded = wait_for_ready(&pool, &fresh);
    assert_eq!((decoded.width, decoded.height), (160, 120));
    assert_eq!(pool.cached_count(), 3);
    assert!(
        pool.cached_bytes() > per_thumb * 2,
        "trim does not shrink the pool budget"
    );
    assert!(pool.cached_bytes() <= 1024 * 1024);

    pool.trim_to(0);
    assert_eq!(pool.cached_bytes(), 0);
    assert_eq!(pool.cached_count(), 0);
    assert!(pool.get_if_ready(&fresh).is_none());
}

#[test]
fn clear_drops_ready_entries_and_serves_later_requests() {
    let dir = TempDir::new("clear");
    let first = dir.path("clear-1.png");
    let second = dir.path("clear-2.png");
    write_png(&first, 160, 120, [255, 0, 0, 255]);
    write_png(&second, 160, 120, [0, 255, 0, 255]);
    let pool = ThumbnailPool::new(1024 * 1024);
    pool.request_window(1, vec![first.clone(), second.clone()]);
    wait_for_ready(&pool, &first);
    wait_for_ready(&pool, &second);
    assert_eq!(pool.cached_count(), 2);
    assert!(pool.cached_bytes() > 0);

    pool.clear();
    assert_eq!(pool.cached_bytes(), 0);
    assert_eq!(pool.cached_count(), 0);
    assert!(pool.get_if_ready(&first).is_none());
    assert_eq!(pool.get_outcome(&second), ThumbnailLookup::Pending);

    let third = dir.path("clear-3.png");
    write_png(&third, 160, 120, [0, 0, 255, 255]);
    pool.request_window(2, vec![third.clone()]);
    let decoded = wait_for_ready(&pool, &third);
    assert_eq!((decoded.width, decoded.height), (160, 120));
    assert_eq!(pool.cached_count(), 1);
    assert_eq!(pool.cached_bytes(), 160 * 120 * 4);
}

#[test]
fn finish_job_discards_failure_from_cancelled_generation() {
    let inner = PoolInner {
        state: Mutex::new(PoolState::new(1024, DecodeLimits::THUMBNAIL)),
        cv: Condvar::new(),
        slot_width: DEFAULT_THUMBNAIL_SLOT_WIDTH,
        slot_height: DEFAULT_THUMBNAIL_SLOT_HEIGHT,
        raw_decoder: OnceLock::new(),
    };
    {
        let mut state = lock_state(&inner.state);
        state.min_valid_gen = 2;
        state.in_flight.insert(PathBuf::from("cancelled.png"), 1);
    }
    let job = ThumbnailJob {
        generation: 1,
        epoch: 0,
        path: PathBuf::from("cancelled.png"),
    };
    finish_job(&inner, job, None, None, None);
    let state = lock_state(&inner.state);
    assert!(state.failed.is_empty());
}

#[test]
fn raw_thumbnail_decoder_hook_serves_raw_files_and_leaves_png_untouched() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let dir = TempDir::new("raw_hook");
    let raw_path = dir.path("sample.dng");
    let png_path = dir.path("sample.png");
    fs::write(&raw_path, b"synthetic-raw-bytes").expect("write dummy dng");
    write_png(&png_path, 40, 30, [10, 20, 30, 255]);

    let raw_calls = Arc::new(AtomicUsize::new(0));
    let raw_calls_cb = Arc::clone(&raw_calls);
    let pool = ThumbnailPool::new(1024 * 1024).with_raw_thumbnail_decoder(Arc::new(
        move |_path, _limits| {
            raw_calls_cb.fetch_add(1, Ordering::SeqCst);
            Ok(DecodedImage::from_rgba8(
                4,
                2,
                [255, 0, 0, 255].repeat(8),
                FormatKind::Raw,
            ))
        },
    ));

    pool.request_window(1, vec![raw_path.clone(), png_path.clone()]);
    let raw_thumb = wait_for_ready(&pool, &raw_path);
    let png_thumb = wait_for_ready(&pool, &png_path);
    assert_eq!((raw_thumb.width, raw_thumb.height), (4, 2));
    assert_eq!((png_thumb.width, png_thumb.height), (40, 30));
    assert_eq!(raw_calls.load(Ordering::SeqCst), 1);
}

#[test]
fn thumbnails_carry_real_or_effective_source_color_info() {
    use rv_core::{ColorPrimaries, TransferFunction};
    let p3 = ColorInfo {
        primaries: ColorPrimaries::DisplayP3,
        transfer: TransferFunction::Srgb,
        icc_profile: Some(Arc::from(vec![1_u8, 2, 3])),
        icc_description: Some("Display P3".to_owned()),
        ..ColorInfo::srgb()
    };
    let rgba8 = DecodedImage::from_rgba8(2, 2, [180, 120, 60, 255].repeat(4), FormatKind::Png)
        .with_color(p3.clone());
    let thumb = make_thumbnail(&rgba8, 160, 120).expect("RGBA8 thumbnail");
    assert_eq!(
        thumb.color, p3,
        "RGBA8 thumbnail keeps the real decoded source ColorInfo"
    );

    let linear_hdr = ColorInfo {
        primaries: ColorPrimaries::Bt2020,
        transfer: TransferFunction::Linear,
        is_hdr: true,
        hdr_metadata: Some(rv_core::HdrMetadata {
            max_cll: Some(1000),
            max_fall: Some(400),
            ..rv_core::HdrMetadata::default()
        }),
        icc_profile: Some(Arc::from(vec![9_u8, 8, 7])),
        icc_description: Some("wide gamut".to_owned()),
        gain_map: None,
    };
    let rgba16f = DecodedImage::from_rgba16f(
        2,
        2,
        [0x3c00, 0x3800, 0x3400, 0x3c00].repeat(4),
        FormatKind::Hdr,
    )
    .with_color(linear_hdr.clone());
    let thumb = make_thumbnail(&rgba16f, 160, 120).expect("Rgba16F thumbnail");
    assert_eq!(
        thumb.color,
        crate::color::srgb_encoded_fallback_color_info(&linear_hdr)
    );
    assert_eq!(thumb.color.primaries, ColorPrimaries::Bt2020);
    assert_eq!(thumb.color.transfer, TransferFunction::Srgb);
    assert!(!thumb.color.is_hdr);
    assert!(thumb.color.icc_profile.is_none());
}
