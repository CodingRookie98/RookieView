// SPDX-License-Identifier: GPL-3.0-only
//! Contract tests for the bounded, generation-aware `ThumbnailPool`.

mod common;

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use rv_image::thumbnail::{
    DEFAULT_THUMBNAIL_BUDGET_BYTES, DEFAULT_THUMBNAIL_SLOT_HEIGHT, DEFAULT_THUMBNAIL_SLOT_WIDTH,
    ThumbnailImage, ThumbnailPool, fit_dimensions,
};

const WAIT_TIMEOUT: Duration = Duration::from_secs(10);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "rv_image_thumb_{prefix}_{}_{}",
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
    write_dynamic_png(path, DynamicImage::ImageRgba8(image));
}

fn write_pattern_png(path: &Path, width: u32, height: u32) {
    let image = RgbaImage::from_fn(width, height, |x, y| {
        let seed = x.wrapping_mul(73) ^ y.wrapping_mul(151);
        Rgba([
            (seed & 0xff) as u8,
            ((seed >> 8) & 0xff) as u8,
            ((seed >> 16) & 0xff) as u8,
            255,
        ])
    });
    write_dynamic_png(path, DynamicImage::ImageRgba8(image));
}

fn write_dynamic_png(path: &Path, image: DynamicImage) {
    let mut bytes = Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, ImageFormat::Png)
        .unwrap_or_else(|error| panic!("encode png {}: {error}", path.display()));
    fs::write(path, bytes.into_inner())
        .unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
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

fn wait_until(mut condition: impl FnMut() -> bool, what: &str) {
    let deadline = Instant::now() + WAIT_TIMEOUT;
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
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
fn fit_dimensions_preserves_aspect_within_default_slot_and_never_upscales() {
    assert_eq!(DEFAULT_THUMBNAIL_BUDGET_BYTES, 64 * 1024 * 1024);
    assert_eq!(
        (DEFAULT_THUMBNAIL_SLOT_WIDTH, DEFAULT_THUMBNAIL_SLOT_HEIGHT),
        (160, 120)
    );

    let cases = [
        ((400, 200), (160, 80)),
        ((200, 400), (60, 120)),
        ((500, 500), (120, 120)),
        ((100, 80), (100, 80)),
        ((160, 120), (160, 120)),
        ((3, 2), (3, 2)),
        ((16384, 1), (160, 1)),
        ((1, 16384), (1, 120)),
        ((170, 130), (157, 120)),
        ((0, 100), (0, 0)),
        ((100, 0), (0, 0)),
    ];
    for ((source_width, source_height), expected) in cases {
        let fitted = fit_dimensions(
            source_width,
            source_height,
            DEFAULT_THUMBNAIL_SLOT_WIDTH,
            DEFAULT_THUMBNAIL_SLOT_HEIGHT,
        );
        assert_eq!(fitted, expected, "fit {source_width}x{source_height}");
    }

    assert_eq!(fit_dimensions(400, 200, 0, 120), (0, 0));
    assert_eq!(fit_dimensions(400, 200, 160, 0), (0, 0));
}

#[test]
fn default_pool_generates_fitted_solid_thumbnails_for_window() {
    let dir = TempDir::new("default_window");
    let landscape = dir.path("landscape.png");
    let portrait = dir.path("portrait.png");
    let square = dir.path("square.png");
    let small = dir.path("small.png");
    let exact = dir.path("exact.png");
    write_png(&landscape, 400, 200, [200, 30, 30, 255]);
    write_png(&portrait, 200, 400, [30, 200, 30, 255]);
    write_png(&square, 300, 300, [30, 30, 200, 255]);
    write_png(&small, 40, 30, [210, 210, 30, 255]);
    write_png(&exact, 160, 120, [30, 210, 210, 255]);

    let pool = ThumbnailPool::default();
    assert_eq!(
        pool.slot_dimensions(),
        (DEFAULT_THUMBNAIL_SLOT_WIDTH, DEFAULT_THUMBNAIL_SLOT_HEIGHT)
    );
    pool.request_window(
        1,
        vec![
            landscape.clone(),
            portrait.clone(),
            square.clone(),
            small.clone(),
            exact.clone(),
        ],
    );

    let cases = [
        (&landscape, (160, 80), [200, 30, 30, 255]),
        (&portrait, (60, 120), [30, 200, 30, 255]),
        (&square, (120, 120), [30, 30, 200, 255]),
        (&small, (40, 30), [210, 210, 30, 255]),
        (&exact, (160, 120), [30, 210, 210, 255]),
    ];
    let mut expected_bytes = 0usize;
    for (path, (width, height), color) in cases {
        let thumbnail = wait_for_ready(&pool, path);
        assert_eq!((thumbnail.width, thumbnail.height), (width, height));
        assert_eq!(thumbnail.byte_len(), width as usize * height as usize * 4);
        assert_solid(&thumbnail, color);
        expected_bytes += width as usize * height as usize * 4;
    }
    assert_eq!(pool.cached_count(), 5);
    assert_eq!(pool.cached_bytes(), expected_bytes);
}

#[test]
fn custom_slot_is_honoured_for_downsampling() {
    let dir = TempDir::new("custom_slot");
    let path = dir.path("wide.png");
    write_png(&path, 100, 50, [11, 22, 33, 255]);

    let pool = ThumbnailPool::with_slot(1024 * 1024, 32, 32);
    assert_eq!(pool.slot_dimensions(), (32, 32));
    pool.request_window(1, vec![path.clone()]);
    let thumbnail = wait_for_ready(&pool, &path);
    assert_eq!((thumbnail.width, thumbnail.height), (32, 16));
    assert_solid(&thumbnail, [11, 22, 33, 255]);
    assert_eq!(pool.cached_count(), 1);
    assert_eq!(pool.cached_bytes(), 32 * 16 * 4);
}

#[test]
fn lru_budget_evicts_least_recently_used_thumbnail() {
    let dir = TempDir::new("lru_budget");
    let first = dir.path("first.png");
    let second = dir.path("second.png");
    let third = dir.path("third.png");
    write_png(&first, 160, 120, [200, 0, 0, 255]);
    write_png(&second, 160, 120, [0, 200, 0, 255]);
    write_png(&third, 160, 120, [0, 0, 200, 255]);

    let thumbnail_bytes = 160 * 120 * 4;
    // Exactly two 160x120 thumbnails fit under this budget.
    let pool = ThumbnailPool::new(thumbnail_bytes * 2);

    pool.request_window(1, vec![first.clone()]);
    wait_for_ready(&pool, &first);
    pool.request_window(2, vec![second.clone()]);
    wait_for_ready(&pool, &second);
    assert_eq!(pool.cached_count(), 2);
    assert_eq!(pool.cached_bytes(), thumbnail_bytes * 2);

    // Mark the first entry as most recently used; the second becomes the LRU victim.
    assert!(pool.get_if_ready(&first).is_some());

    pool.request_window(3, vec![third.clone()]);
    let third_thumb = wait_for_ready(&pool, &third);
    assert_eq!((third_thumb.width, third_thumb.height), (160, 120));

    assert_eq!(pool.cached_count(), 2);
    assert_eq!(pool.cached_bytes(), thumbnail_bytes * 2);
    assert!(
        pool.get_if_ready(&second).is_none(),
        "LRU entry must be evicted"
    );
    assert!(
        pool.get_if_ready(&first).is_some(),
        "recently used entry stays"
    );
    assert!(pool.get_if_ready(&third).is_some(), "new entry stays");
}

#[test]
fn cancel_older_than_discards_pending_generation_and_rejects_stale_requests() {
    let dir = TempDir::new("cancel_generation");
    let mut stale_paths = Vec::new();
    for index in 0..5u8 {
        let path = dir.path(&format!("stale_{index}.png"));
        write_png(
            &path,
            640,
            480,
            [u8::wrapping_mul(index, 30), 100, 150, 255],
        );
        stale_paths.push(path);
    }
    let fresh = dir.path("fresh.png");
    write_png(&fresh, 320, 240, [10, 220, 10, 255]);
    let ignored = dir.path("ignored.png");
    write_png(&ignored, 320, 240, [220, 10, 10, 255]);

    let pool = ThumbnailPool::default();
    pool.request_window(1, stale_paths.clone());
    // Cancels every queued generation-1 job; any already in-flight result is discarded.
    pool.cancel_older_than(2);
    pool.request_window(2, vec![fresh.clone()]);

    let fresh_thumb = wait_for_ready(&pool, &fresh);
    assert_eq!((fresh_thumb.width, fresh_thumb.height), (160, 120));
    assert_solid(&fresh_thumb, [10, 220, 10, 255]);

    // A stale generation request arriving after generation 2 must be ignored outright.
    pool.request_window(1, vec![ignored.clone()]);
    thread::sleep(Duration::from_millis(150));

    assert!(pool.get_if_ready(&ignored).is_none());
    for stale in &stale_paths {
        assert!(
            pool.get_if_ready(stale).is_none(),
            "cancelled stale job {} must not be cached",
            stale.display()
        );
    }
    assert_eq!(pool.cached_count(), 1);
    assert_eq!(pool.cached_bytes(), 160 * 120 * 4);
}

#[test]
fn newer_window_supersedes_older_window_and_serves_current_generation_first() {
    let dir = TempDir::new("window_priority");
    let mut old_paths = Vec::new();
    for index in 0..6u8 {
        let path = dir.path(&format!("old_{index}.png"));
        write_png(&path, 640, 480, [u8::wrapping_mul(index, 25), 60, 120, 255]);
        old_paths.push(path);
    }
    let fresh_a = dir.path("fresh_a.png");
    let fresh_b = dir.path("fresh_b.png");
    write_png(&fresh_a, 480, 360, [250, 200, 10, 255]);
    write_png(&fresh_b, 360, 480, [10, 200, 250, 255]);

    let pool = ThumbnailPool::default();
    pool.request_window(10, old_paths.clone());
    pool.request_window(11, vec![fresh_a.clone(), fresh_b.clone()]);

    let a = wait_for_ready(&pool, &fresh_a);
    let b = wait_for_ready(&pool, &fresh_b);
    assert_eq!((a.width, a.height), (160, 120));
    assert_eq!((b.width, b.height), (90, 120));
    assert_solid(&a, [250, 200, 10, 255]);
    assert_solid(&b, [10, 200, 250, 255]);

    thread::sleep(Duration::from_millis(150));
    for path in &old_paths {
        assert!(
            pool.get_if_ready(path).is_none(),
            "superseded generation-10 job {} must not be cached",
            path.display()
        );
    }
    assert_eq!(pool.cached_count(), 2);
}

#[test]
fn hot_swap_evicts_cached_thumbnail_when_content_modified_or_length_changes() {
    let dir = TempDir::new("hot_swap");
    let path = dir.path("swap.png");
    write_png(&path, 40, 30, [200, 30, 30, 255]);

    let pool = ThumbnailPool::default();
    pool.request_window(1, vec![path.clone()]);
    let first = wait_for_ready(&pool, &path);
    assert_eq!((first.width, first.height), (40, 30));
    assert_solid(&first, [200, 30, 30, 255]);
    assert_eq!(pool.cached_count(), 1);

    // Overwrite with new content (length and modified time change).
    write_png(&path, 40, 30, [20, 200, 20, 255]);
    assert!(
        pool.get_if_ready(&path).is_none(),
        "changed file must evict old thumbnail"
    );
    assert_eq!(pool.cached_count(), 0);
    assert_eq!(pool.cached_bytes(), 0);

    pool.request_window(2, vec![path.clone()]);
    let second = wait_for_ready(&pool, &path);
    assert_solid(&second, [20, 200, 20, 255]);

    // Same byte length, only the modified timestamp changes: cache must still invalidate.
    let metadata_before = fs::metadata(&path).unwrap_or_else(|error| panic!("metadata: {error}"));
    let len_before = metadata_before.len();
    let modified_before = metadata_before
        .modified()
        .unwrap_or_else(|error| panic!("modified: {error}"));
    let same_bytes =
        fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    thread::sleep(Duration::from_millis(30));
    fs::write(&path, &same_bytes)
        .unwrap_or_else(|error| panic!("rewrite {}: {error}", path.display()));
    let metadata_touch = fs::metadata(&path).unwrap_or_else(|error| panic!("metadata: {error}"));
    assert_eq!(metadata_touch.len(), len_before);
    assert_ne!(
        metadata_touch
            .modified()
            .unwrap_or_else(|error| panic!("modified: {error}")),
        modified_before,
        "rewrite must advance the modified timestamp"
    );
    assert!(
        pool.get_if_ready(&path).is_none(),
        "modified-only change must evict cached thumbnail"
    );
    assert_eq!(pool.cached_count(), 0);

    // Same modified timestamp, only the length changes: cache must still invalidate.
    pool.request_window(3, vec![path.clone()]);
    let third = wait_for_ready(&pool, &path);
    assert_solid(&third, [20, 200, 20, 255]);
    let metadata_anchor = fs::metadata(&path).unwrap_or_else(|error| panic!("metadata: {error}"));
    let len_anchor = metadata_anchor.len();
    let modified_anchor = metadata_anchor
        .modified()
        .unwrap_or_else(|error| panic!("modified: {error}"));
    write_pattern_png(&path, 60, 30);
    let handle = fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap_or_else(|error| panic!("open {}: {error}", path.display()));
    handle
        .set_modified(modified_anchor)
        .unwrap_or_else(|error| panic!("restore modified time: {error}"));
    drop(handle);
    let metadata_len = fs::metadata(&path).unwrap_or_else(|error| panic!("metadata: {error}"));
    assert_ne!(metadata_len.len(), len_anchor);
    assert_eq!(
        metadata_len
            .modified()
            .unwrap_or_else(|error| panic!("modified: {error}")),
        modified_anchor
    );
    assert!(
        pool.get_if_ready(&path).is_none(),
        "length-only change must evict cached thumbnail"
    );
    assert_eq!(pool.cached_count(), 0);

    pool.request_window(4, vec![path.clone()]);
    let fourth = wait_for_ready(&pool, &path);
    assert_eq!((fourth.width, fourth.height), (60, 30));
    assert_eq!(&fourth.rgba8[..4], &[0, 0, 0, 255]);
    assert_eq!(pool.cached_count(), 1);
    assert_eq!(pool.cached_bytes(), 60 * 30 * 4);
}

#[test]
fn bad_missing_and_unsupported_paths_do_not_block_neighbor_thumbnails() {
    let dir = TempDir::new("fault_isolation");
    let good_a = dir.path("good_a.png");
    let good_b = dir.path("good_b.png");
    write_png(&good_a, 320, 240, [10, 20, 30, 255]);
    write_png(&good_b, 64, 48, [40, 50, 60, 255]);

    let corrupt = dir.path("corrupt.png");
    fs::write(&corrupt, b"not a real png").unwrap_or_else(|error| panic!("write corrupt: {error}"));
    let empty = dir.path("empty.png");
    fs::write(&empty, b"").unwrap_or_else(|error| panic!("write empty: {error}"));
    let unsupported = dir.path("note.txt");
    fs::write(&unsupported, b"plain text")
        .unwrap_or_else(|error| panic!("write unsupported: {error}"));
    let missing = dir.path("missing.png");

    let pool = ThumbnailPool::default();
    pool.request_window(
        1,
        vec![
            corrupt.clone(),
            missing.clone(),
            empty.clone(),
            unsupported.clone(),
            good_a.clone(),
            good_b.clone(),
        ],
    );

    let a = wait_for_ready(&pool, &good_a);
    let b = wait_for_ready(&pool, &good_b);
    assert_eq!((a.width, a.height), (160, 120));
    assert_solid(&a, [10, 20, 30, 255]);
    assert_eq!((b.width, b.height), (64, 48));
    assert_solid(&b, [40, 50, 60, 255]);

    thread::sleep(Duration::from_millis(50));
    for bad in [&corrupt, &missing, &empty, &unsupported] {
        assert!(
            pool.get_if_ready(bad).is_none(),
            "{} must not produce a cached thumbnail",
            bad.display()
        );
    }
    assert_eq!(pool.cached_count(), 2);
    assert_eq!(pool.cached_bytes(), 160 * 120 * 4 + 64 * 48 * 4);
}

#[test]
fn concurrent_request_get_and_cancel_are_safe_before_drop() {
    let dir = TempDir::new("concurrent");
    let mut paths = Vec::new();
    for index in 0..4u8 {
        let path = dir.path(&format!("img_{index}.png"));
        write_png(&path, 200, 150, [u8::wrapping_mul(index, 50), 80, 120, 255]);
        paths.push(path);
    }

    let pool = Arc::new(ThumbnailPool::new(8 * 1024 * 1024));
    let mut handles = Vec::new();
    for worker in 0..4u64 {
        let pool = Arc::clone(&pool);
        let paths = paths.clone();
        handles.push(thread::spawn(move || {
            for round in 0..5u64 {
                let generation = worker * 100 + round + 1;
                pool.request_window(generation, paths.clone());
                for path in &paths {
                    let _ = pool.get_if_ready(path);
                }
                pool.cancel_older_than(generation.saturating_sub(2));
            }
        }));
    }
    for handle in handles {
        if handle.join().is_err() {
            panic!("concurrent requester thread panicked");
        }
    }

    // Final window after all concurrent requesters settle must converge.
    pool.request_window(1000, paths.clone());
    for path in &paths {
        let thumbnail = wait_for_ready(&pool, path);
        assert_eq!((thumbnail.width, thumbnail.height), (160, 120));
    }
    wait_until(|| pool.cached_count() == 4, "all four thumbnails cached");
}

#[test]
fn drop_shuts_down_and_joins_workers_without_hanging() {
    let dir = TempDir::new("shutdown");
    let mut paths = Vec::new();
    for index in 0..6u8 {
        let path = dir.path(&format!("img_{index}.png"));
        write_png(
            &path,
            480,
            360,
            [u8::wrapping_mul(index, 20), 100, 150, 255],
        );
        paths.push(path);
    }

    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let pool = ThumbnailPool::default();
        pool.request_window(1, paths);
        drop(pool);
        let _ = sender.send(());
    });
    receiver
        .recv_timeout(WAIT_TIMEOUT)
        .expect("dropping ThumbnailPool with active work must not hang");
}
