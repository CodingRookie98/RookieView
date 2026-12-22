// SPDX-License-Identifier: GPL-3.0-only
//! v0.2.1 T-1 failure-cache, cancellation, hot-replace and thumbnail decode-limit contracts.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use rv_core::{FormatKind, ImageError};
use rv_image::thumbnail::{
    DEFAULT_THUMBNAIL_BUDGET_BYTES, DEFAULT_THUMBNAIL_SLOT_HEIGHT, DEFAULT_THUMBNAIL_SLOT_WIDTH,
    ThumbnailImage, ThumbnailLookup, ThumbnailPool,
};
use rv_image::{DecodeLimits, decode_bytes, decode_bytes_with_limits};

const WAIT_TIMEOUT: Duration = Duration::from_secs(10);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "rv_image_thumb_limits_{prefix}_{}_{}",
            std::process::id(),
            id
        ));
        fs::create_dir_all(&path).unwrap_or_else(|error| panic!("create temp dir: {error}"));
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
        .unwrap_or_else(|error| panic!("encode png {}: {error}", path.display()));
    fs::write(path, bytes.into_inner())
        .unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

fn wait_until(mut condition: impl FnMut() -> bool, what: &str) {
    let deadline = Instant::now() + WAIT_TIMEOUT;
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn wait_for_ready(pool: &ThumbnailPool, path: &Path) -> Arc<ThumbnailImage> {
    let deadline = Instant::now() + WAIT_TIMEOUT;
    loop {
        if let Some(thumbnail) = pool.get_if_ready(path) {
            return thumbnail;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for thumbnail {}",
            path.display()
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn assert_solid(image: &ThumbnailImage, expected: [u8; 4]) {
    assert_eq!(
        image.rgba8.len(),
        image.width as usize * image.height as usize * 4,
        "rgba byte length must match dimensions"
    );
    for (index, pixel) in image.rgba8.as_chunks::<4>().0.iter().enumerate() {
        assert_eq!(pixel, &expected, "pixel {index} mismatch");
    }
}

#[test]
fn broken_and_missing_files_transition_from_pending_to_failed() {
    let dir = TempDir::new("failed_transition");
    let corrupt = dir.path("corrupt.png");
    fs::write(&corrupt, b"not a real png").unwrap_or_else(|error| panic!("write corrupt: {error}"));
    let missing = dir.path("missing.png");

    let pool = ThumbnailPool::default();
    assert_eq!(pool.get_outcome(&corrupt), ThumbnailLookup::Pending);
    assert_eq!(pool.get_outcome(&missing), ThumbnailLookup::Pending);
    assert!(pool.get_if_ready(&corrupt).is_none());
    assert!(pool.get_if_ready(&missing).is_none());

    pool.request_window(1, vec![corrupt.clone(), missing.clone()]);
    wait_until(
        || matches!(pool.get_outcome(&corrupt), ThumbnailLookup::Failed),
        "corrupt file failed outcome",
    );
    wait_until(
        || matches!(pool.get_outcome(&missing), ThumbnailLookup::Failed),
        "missing file failed outcome",
    );
    assert!(pool.get_if_ready(&corrupt).is_none());
    assert!(pool.get_if_ready(&missing).is_none());
    assert_eq!(pool.cached_count(), 0);
}

#[test]
fn replacing_broken_file_with_valid_png_invalidates_failed_entry_and_decodes_ready() {
    let dir = TempDir::new("replace_failed");
    let path = dir.path("replace.png");
    fs::write(&path, b"not a real png").unwrap_or_else(|error| panic!("write corrupt: {error}"));
    let pool = ThumbnailPool::default();
    pool.request_window(1, vec![path.clone()]);
    wait_until(
        || matches!(pool.get_outcome(&path), ThumbnailLookup::Failed),
        "initial failed outcome",
    );

    write_png(&path, 40, 30, [20, 200, 30, 255]);
    assert_eq!(pool.get_outcome(&path), ThumbnailLookup::Pending);
    pool.request_window(2, vec![path.clone()]);
    let thumbnail = wait_for_ready(&pool, &path);
    assert_eq!((thumbnail.width, thumbnail.height), (40, 30));
    assert_solid(&thumbnail, [20, 200, 30, 255]);
    assert_eq!(
        pool.get_outcome(&path),
        ThumbnailLookup::Ready(Arc::clone(&thumbnail))
    );
}

#[test]
fn creating_previously_missing_file_invalidates_failed_entry() {
    let dir = TempDir::new("create_missing");
    let path = dir.path("appears.png");
    let pool = ThumbnailPool::default();
    pool.request_window(1, vec![path.clone()]);
    wait_until(
        || matches!(pool.get_outcome(&path), ThumbnailLookup::Failed),
        "missing file failed outcome",
    );

    write_png(&path, 32, 24, [90, 40, 220, 255]);
    assert_eq!(pool.get_outcome(&path), ThumbnailLookup::Pending);
    pool.request_window(2, vec![path.clone()]);
    let thumbnail = wait_for_ready(&pool, &path);
    assert_eq!((thumbnail.width, thumbnail.height), (32, 24));
    assert_solid(&thumbnail, [90, 40, 220, 255]);
}

#[test]
fn failed_cache_is_bounded_at_max_entries() {
    let dir = TempDir::new("failed_bound");
    let paths: Vec<PathBuf> = (0..1050)
        .map(|index| {
            let path = dir.path(&format!("bad_{index:04}.png"));
            fs::write(&path, b"x")
                .unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
            path
        })
        .collect();
    let pool = ThumbnailPool::default();
    pool.request_window(1, paths[..30].to_vec());
    wait_until(
        || {
            paths[..30]
                .iter()
                .all(|path| matches!(pool.get_outcome(path), ThumbnailLookup::Failed))
        },
        "first 30 failed entries cached",
    );
    pool.request_window(2, paths[30..].to_vec());
    wait_until(
        || {
            paths[30..]
                .iter()
                .all(|path| matches!(pool.get_outcome(path), ThumbnailLookup::Failed))
        },
        "remaining failed entries cached",
    );
    let failed_first_30 = paths[..30]
        .iter()
        .filter(|path| matches!(pool.get_outcome(path), ThumbnailLookup::Failed))
        .count();
    let failed_total = paths
        .iter()
        .filter(|path| matches!(pool.get_outcome(path), ThumbnailLookup::Failed))
        .count();
    assert_eq!(
        failed_first_30, 4,
        "inserting 1020 newer failures must evict the oldest 26 of the first 30"
    );
    assert_eq!(
        failed_total, 1024,
        "failed cache must stay bounded at 1024 entries"
    );
}

#[test]
fn cancelled_generation_failure_does_not_poison_failed_cache() {
    let dir = TempDir::new("cancelled_failed");
    let corrupt = dir.path("cancelled.png");
    fs::write(&corrupt, b"not a real png").unwrap_or_else(|error| panic!("write corrupt: {error}"));
    let marker = dir.path("marker.png");
    write_png(&marker, 16, 16, [1, 2, 3, 255]);

    let started = Arc::new(Barrier::new(3));
    let release = Arc::new(Barrier::new(3));
    let init_started = Arc::clone(&started);
    let init_release = Arc::clone(&release);
    let init: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        init_started.wait();
        init_release.wait();
    });
    let pool = ThumbnailPool::with_options(
        DEFAULT_THUMBNAIL_BUDGET_BYTES,
        DEFAULT_THUMBNAIL_SLOT_WIDTH,
        DEFAULT_THUMBNAIL_SLOT_HEIGHT,
        DecodeLimits::THUMBNAIL,
        Some(init),
    );
    started.wait();
    pool.request_window(1, vec![corrupt.clone()]);
    pool.cancel_older_than(2);
    release.wait();
    pool.request_window(2, vec![marker.clone()]);
    let thumbnail = wait_for_ready(&pool, &marker);
    assert_eq!((thumbnail.width, thumbnail.height), (16, 16));
    assert_eq!(pool.get_outcome(&corrupt), ThumbnailLookup::Pending);
    assert!(pool.get_if_ready(&corrupt).is_none());
    assert_eq!(pool.cached_count(), 1);
}

#[test]
fn decode_bytes_with_thumbnail_limits_rejects_over_16mp_while_default_allows_or_checks_separately()
{
    assert_eq!(DecodeLimits::THUMBNAIL.max_file_bytes, 32 * 1024 * 1024);
    assert_eq!(DecodeLimits::THUMBNAIL.max_dimension, 8_192);
    assert_eq!(DecodeLimits::THUMBNAIL.max_pixels, 16_000_000);
    assert_eq!(DecodeLimits::THUMBNAIL.max_decode_alloc, 256 * 1024 * 1024);
    assert_eq!(
        (
            DecodeLimits::DEFAULT.serialize_avif,
            DecodeLimits::THUMBNAIL.serialize_avif,
        ),
        (false, true)
    );
    assert_eq!(DecodeLimits::DEFAULT.max_pixels, 50_000_000);

    let bytes = header_only_png(4001, 4001);
    assert_eq!(4001u64 * 4001, 16_008_001);

    let thumbnail =
        decode_bytes_with_limits(&bytes, Some(FormatKind::Png), DecodeLimits::THUMBNAIL);
    assert!(
        matches!(thumbnail, Err(ImageError::TooLarge(_))),
        "16,008,001 px must be rejected by thumbnail limits: {thumbnail:?}"
    );

    let default = decode_bytes(&bytes, Some(FormatKind::Png));
    assert!(
        !matches!(default, Err(ImageError::TooLarge(_))),
        "default limits must not reject 16 MP at the pixel gate: {default:?}"
    );
}

#[test]
fn concurrent_get_outcome_and_hot_replace_never_evict_fresh_entry() {
    let dir = TempDir::new("concurrent_hot_replace");
    let path = dir.path("hot.png");
    write_png(&path, 40, 30, [200, 30, 30, 255]);

    let pool = Arc::new(ThumbnailPool::default());
    pool.request_window(1, vec![path.clone()]);
    let initial = wait_for_ready(&pool, &path);
    assert_eq!((initial.width, initial.height), (40, 30));

    let stop = Arc::new(AtomicBool::new(false));
    let mut readers = Vec::new();
    for _ in 0..4 {
        let pool = Arc::clone(&pool);
        let stop = Arc::clone(&stop);
        let path = path.clone();
        readers.push(thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let _ = pool.get_outcome(&path);
                thread::yield_now();
            }
        }));
    }

    let mut generation = 1u64;
    for round in 0..40u32 {
        let (width, height, color) = if round % 2 == 0 {
            (80, 60, [20, 200, 30, 255])
        } else {
            (40, 30, [30, 30, 220, 255])
        };
        write_png(&path, width, height, color);
        generation += 1;
        pool.request_window(generation, vec![path.clone()]);
        let deadline = Instant::now() + WAIT_TIMEOUT;
        let thumbnail = loop {
            if let ThumbnailLookup::Ready(thumbnail) = pool.get_outcome(&path)
                && thumbnail.width == width
                && thumbnail.height == height
            {
                break thumbnail;
            }
            assert!(
                Instant::now() < deadline,
                "round {round}: fresh thumbnail was evicted before it could be observed"
            );
            thread::sleep(Duration::from_millis(2));
        };
        assert_solid(&thumbnail, color);
    }

    stop.store(true, Ordering::Relaxed);
    for reader in readers {
        if reader.join().is_err() {
            panic!("reader thread panicked");
        }
    }
    match pool.get_outcome(&path) {
        ThumbnailLookup::Ready(thumbnail) => {
            assert_eq!((thumbnail.width, thumbnail.height), (40, 30));
            assert_solid(&thumbnail, [30, 30, 220, 255]);
        }
        other => panic!("fresh final entry must stay readable, got {other:?}"),
    }
}

fn header_only_png(width: u32, height: u32) -> Vec<u8> {
    let mut ihdr = Vec::with_capacity(17);
    ihdr.extend_from_slice(b"IHDR");
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    png.extend_from_slice(&13u32.to_be_bytes());
    png.extend_from_slice(&ihdr);
    png.extend_from_slice(&crc32(&ihdr).to_be_bytes());
    let idat_data = [0x78, 0x9C, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01];
    let mut idat = Vec::with_capacity(4 + idat_data.len());
    idat.extend_from_slice(b"IDAT");
    idat.extend_from_slice(&idat_data);
    png.extend_from_slice(&(idat_data.len() as u32).to_be_bytes());
    png.extend_from_slice(&idat);
    png.extend_from_slice(&crc32(&idat).to_be_bytes());
    png.extend_from_slice(&0u32.to_be_bytes());
    png.extend_from_slice(b"IEND");
    png.extend_from_slice(&crc32(b"IEND").to_be_bytes());
    png
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}
