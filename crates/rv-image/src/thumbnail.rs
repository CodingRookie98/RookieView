// SPDX-License-Identifier: GPL-3.0-only
//! Bounded background thumbnail pool with generation-aware windowing and LRU byte budget.
//!
//! [`ThumbnailPool`] is fully isolated from [`PrefetchPool`](crate::prefetch::PrefetchPool): it
//! owns its own pair of named `rv-thumb-*` worker threads and its own bounded cache, so
//! main-image prefetch slots are never consumed and `T-03` first-frame latency cannot regress.
//! Targets are fitted proportionally into a default `160x120` slot without upscaling, downsampled
//! with a fast box filter, and keyed by the same `FileStamp` semantics used by the prefetch cache
//! so hot-replaced files invalidate automatically.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};

use rv_core::DecodedImage;

use crate::prefetch::FileStamp;

/// Default memory budget for [`ThumbnailPool`]: 64 MiB of cached RGBA8 thumbnail pixels.
pub const DEFAULT_THUMBNAIL_BUDGET_BYTES: usize = 64 * 1024 * 1024;

/// Default target slot width for fitted thumbnails, in pixels.
pub const DEFAULT_THUMBNAIL_SLOT_WIDTH: u32 = 160;

/// Default target slot height for fitted thumbnails, in pixels.
pub const DEFAULT_THUMBNAIL_SLOT_HEIGHT: u32 = 120;

const WORKER_COUNT: usize = 2;

/// Downsampled RGBA8 thumbnail fitted inside the pool's target slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThumbnailImage {
    /// Thumbnail width in pixels (`<=` the pool slot width).
    pub width: u32,
    /// Thumbnail height in pixels (`<=` the pool slot height).
    pub height: u32,
    /// Tightly packed, non-premultiplied RGBA8 pixels in row-major order.
    pub rgba8: Vec<u8>,
}

impl ThumbnailImage {
    /// Number of bytes occupied by the RGBA8 pixel buffer.
    pub fn byte_len(&self) -> usize {
        self.rgba8.len()
    }
}

/// Compute the proportional fit of `source_width x source_height` into `slot_width x slot_height`.
///
/// Never upscales and never stretches: if the source already fits inside the slot, its size is
/// returned unchanged. Returns `(0, 0)` when the source or slot has a zero dimension.
pub fn fit_dimensions(
    source_width: u32,
    source_height: u32,
    slot_width: u32,
    slot_height: u32,
) -> (u32, u32) {
    if source_width == 0 || source_height == 0 || slot_width == 0 || slot_height == 0 {
        return (0, 0);
    }
    if source_width <= slot_width && source_height <= slot_height {
        return (source_width, source_height);
    }
    let src_w = u64::from(source_width);
    let src_h = u64::from(source_height);
    let slot_w = u64::from(slot_width);
    let slot_h = u64::from(slot_height);
    if slot_w.saturating_mul(src_h) <= slot_h.saturating_mul(src_w) {
        let height = round_div(src_h.saturating_mul(slot_w), src_w).clamp(1, slot_h);
        (slot_width, height as u32)
    } else {
        let width = round_div(src_w.saturating_mul(slot_h), src_h).clamp(1, slot_w);
        (width as u32, slot_height)
    }
}

fn round_div(numerator: u64, denominator: u64) -> u64 {
    if denominator == 0 {
        return 0;
    }
    numerator.saturating_add(denominator / 2) / denominator
}

fn make_thumbnail(
    image: &DecodedImage,
    slot_width: u32,
    slot_height: u32,
) -> Option<Arc<ThumbnailImage>> {
    let (width, height) = fit_dimensions(image.width, image.height, slot_width, slot_height);
    if width == 0 || height == 0 {
        return None;
    }
    let source_pixels = u64::from(image.width).checked_mul(u64::from(image.height))?;
    let source_len = usize::try_from(source_pixels.checked_mul(4)?).ok()?;
    if image.rgba8.len() != source_len {
        return None;
    }
    let rgba8 = downsample_rgba8(&image.rgba8, image.width, image.height, width, height);
    Some(Arc::new(ThumbnailImage {
        width,
        height,
        rgba8,
    }))
}

/// Fast box-filter downsample. The fitted destination is never larger than the source.
fn downsample_rgba8(source: &[u8], src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> Vec<u8> {
    if src_w == dst_w && src_h == dst_h {
        return source.to_vec();
    }
    let src_w_usize = src_w as usize;
    let dst_w_usize = dst_w as usize;
    let dst_h_usize = dst_h as usize;
    let mut out = Vec::with_capacity(dst_w_usize.saturating_mul(dst_h_usize).saturating_mul(4));
    for dy in 0..dst_h {
        let y0 = box_start(dy, src_h, dst_h);
        let y1 = box_end(dy, src_h, dst_h);
        for dx in 0..dst_w {
            let x0 = box_start(dx, src_w, dst_w);
            let x1 = box_end(dx, src_w, dst_w);
            let mut sums = [0u32; 4];
            let mut count = 0u32;
            for sy in y0..y1 {
                let row_start = sy * src_w_usize;
                for sx in x0..x1 {
                    let offset = (row_start + sx) * 4;
                    let pixel = &source[offset..offset + 4];
                    sums[0] += u32::from(pixel[0]);
                    sums[1] += u32::from(pixel[1]);
                    sums[2] += u32::from(pixel[2]);
                    sums[3] += u32::from(pixel[3]);
                    count += 1;
                }
            }
            let half = count / 2;
            for sum in sums {
                out.push(((sum + half) / count) as u8);
            }
        }
    }
    out
}

fn box_start(index: u32, source: u32, destination: u32) -> usize {
    (u64::from(index) * u64::from(source) / u64::from(destination)) as usize
}

fn box_end(index: u32, source: u32, destination: u32) -> usize {
    let start = box_start(index, source, destination);
    let end = (u64::from(index + 1) * u64::from(source) / u64::from(destination)) as usize;
    end.max(start + 1).min(source as usize)
}

#[derive(Debug)]
struct ThumbnailJob {
    generation: u64,
    path: PathBuf,
}

#[derive(Debug)]
struct CacheEntry {
    path: PathBuf,
    thumbnail: Arc<ThumbnailImage>,
    bytes: usize,
    stamp: FileStamp,
}

#[derive(Debug)]
struct PoolState {
    shutdown: bool,
    min_valid_gen: u64,
    queue: VecDeque<ThumbnailJob>,
    in_flight: HashMap<PathBuf, u64>,
    lru: VecDeque<CacheEntry>,
    cached_bytes: usize,
    budget_bytes: usize,
}

impl PoolState {
    fn new(budget_bytes: usize) -> Self {
        Self {
            shutdown: false,
            min_valid_gen: 0,
            queue: VecDeque::new(),
            in_flight: HashMap::new(),
            lru: VecDeque::new(),
            cached_bytes: 0,
            budget_bytes,
        }
    }

    fn evict_path(&mut self, path: &Path) {
        if let Some(pos) = self.lru.iter().position(|entry| entry.path == path)
            && let Some(entry) = self.lru.remove(pos)
        {
            self.cached_bytes = self.cached_bytes.saturating_sub(entry.bytes);
        }
    }

    fn touch_lru(&mut self, path: &Path) -> bool {
        let Some(pos) = self.lru.iter().position(|entry| entry.path == path) else {
            return false;
        };
        let current = FileStamp::from_path(path);
        let matches = self
            .lru
            .get(pos)
            .is_some_and(|entry| entry.stamp.matches(current));
        if !matches {
            self.evict_path(path);
            return false;
        }
        if let Some(entry) = self.lru.remove(pos) {
            self.lru.push_back(entry);
        }
        true
    }

    fn get_ready(&mut self, path: &Path) -> Option<Arc<ThumbnailImage>> {
        let pos = self.lru.iter().position(|entry| entry.path == path)?;
        let current = FileStamp::from_path(path);
        let matches = self
            .lru
            .get(pos)
            .is_some_and(|entry| entry.stamp.matches(current));
        if !matches {
            self.evict_path(path);
            return None;
        }
        let entry = self.lru.remove(pos)?;
        let thumbnail = Arc::clone(&entry.thumbnail);
        self.lru.push_back(entry);
        Some(thumbnail)
    }

    fn insert_lru(&mut self, path: PathBuf, thumbnail: Arc<ThumbnailImage>, stamp: FileStamp) {
        self.evict_path(&path);
        if !stamp.matches(FileStamp::from_path(&path)) {
            return;
        }
        let bytes = thumbnail.byte_len();
        if bytes == 0 || bytes > self.budget_bytes || self.budget_bytes == 0 {
            return;
        }
        while self.cached_bytes.saturating_add(bytes) > self.budget_bytes {
            let Some(evicted) = self.lru.pop_front() else {
                break;
            };
            self.cached_bytes = self.cached_bytes.saturating_sub(evicted.bytes);
        }
        self.cached_bytes = self.cached_bytes.saturating_add(bytes);
        self.lru.push_back(CacheEntry {
            path,
            thumbnail,
            bytes,
            stamp,
        });
    }
}

#[derive(Debug)]
struct PoolInner {
    state: Mutex<PoolState>,
    cv: Condvar,
    slot_width: u32,
    slot_height: u32,
}

fn lock_state(state: &Mutex<PoolState>) -> MutexGuard<'_, PoolState> {
    match state.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Bounded background thumbnail pool isolated from [`PrefetchPool`](crate::prefetch::PrefetchPool).
pub struct ThumbnailPool {
    inner: Arc<PoolInner>,
    workers: Vec<JoinHandle<()>>,
}

impl Default for ThumbnailPool {
    fn default() -> Self {
        Self::new(DEFAULT_THUMBNAIL_BUDGET_BYTES)
    }
}

impl ThumbnailPool {
    /// Construct a pool with the default `160x120` slot and a `budget_bytes` LRU byte cap.
    pub fn new(budget_bytes: usize) -> Self {
        Self::with_slot(
            budget_bytes,
            DEFAULT_THUMBNAIL_SLOT_WIDTH,
            DEFAULT_THUMBNAIL_SLOT_HEIGHT,
        )
    }

    /// Construct a pool with an explicit target slot and LRU byte cap.
    pub fn with_slot(budget_bytes: usize, slot_width: u32, slot_height: u32) -> Self {
        let inner = Arc::new(PoolInner {
            state: Mutex::new(PoolState::new(budget_bytes)),
            cv: Condvar::new(),
            slot_width,
            slot_height,
        });
        let mut workers = Vec::with_capacity(WORKER_COUNT);
        for idx in 0..WORKER_COUNT {
            let worker_inner = Arc::clone(&inner);
            if let Ok(handle) = thread::Builder::new()
                .name(format!("rv-thumb-{idx}"))
                .spawn(move || worker_loop(worker_inner))
            {
                workers.push(handle);
            }
        }
        Self { inner, workers }
    }

    /// Target slot dimensions `(width, height)` used for fitted thumbnails.
    pub fn slot_dimensions(&self) -> (u32, u32) {
        (self.inner.slot_width, self.inner.slot_height)
    }

    /// Request thumbnails for the current visible window under a monotonically increasing
    /// generation; queued jobs from older generations are discarded and stale in-flight results
    /// are dropped on completion.
    pub fn request_window(&self, generation: u64, paths: Vec<PathBuf>) {
        let mut state = lock_state(&self.inner.state);
        if state.shutdown || generation < state.min_valid_gen {
            return;
        }
        if generation > state.min_valid_gen {
            state.min_valid_gen = generation;
            state.queue.retain(|job| job.generation >= generation);
        }
        let mut queued_any = false;
        for path in paths {
            if state.touch_lru(&path) {
                continue;
            }
            if state
                .in_flight
                .get(&path)
                .is_some_and(|&in_flight_gen| in_flight_gen >= generation)
            {
                continue;
            }
            if state.queue.iter().any(|job| job.path == path) {
                continue;
            }
            state.queue.push_back(ThumbnailJob { generation, path });
            queued_any = true;
        }
        if queued_any {
            self.inner.cv.notify_all();
        }
    }

    /// Return the cached thumbnail for `path` if ready and its file stamp is still current.
    ///
    /// A changed or missing file evicts its stale entry and returns `None`.
    pub fn get_if_ready(&self, path: &Path) -> Option<Arc<ThumbnailImage>> {
        let mut state = lock_state(&self.inner.state);
        state.get_ready(path)
    }

    /// Cancel queued jobs older than `generation`; in-flight results from older generations are
    /// discarded when they complete.
    pub fn cancel_older_than(&self, generation: u64) {
        let mut state = lock_state(&self.inner.state);
        if generation > state.min_valid_gen {
            state.min_valid_gen = generation;
            state.queue.retain(|job| job.generation >= generation);
        }
    }

    /// Total RGBA8 thumbnail bytes currently resident in the cache.
    pub fn cached_bytes(&self) -> usize {
        lock_state(&self.inner.state).cached_bytes
    }

    /// Number of thumbnails currently resident in the cache.
    pub fn cached_count(&self) -> usize {
        lock_state(&self.inner.state).lru.len()
    }
}

impl Drop for ThumbnailPool {
    fn drop(&mut self) {
        {
            let mut state = lock_state(&self.inner.state);
            state.shutdown = true;
            state.queue.clear();
            self.inner.cv.notify_all();
        }
        for handle in self.workers.drain(..) {
            let _ = handle.join();
        }
    }
}

fn take_next_job(inner: &PoolInner) -> Option<ThumbnailJob> {
    let mut state = lock_state(&inner.state);
    loop {
        if state.shutdown {
            return None;
        }
        if let Some(job) = state.queue.pop_front() {
            if job.generation < state.min_valid_gen {
                continue;
            }
            state.in_flight.insert(job.path.clone(), job.generation);
            return Some(job);
        }
        state = match inner.cv.wait(state) {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
    }
}

fn worker_loop(inner: Arc<PoolInner>) {
    while let Some(job) = take_next_job(&inner) {
        let stamp = FileStamp::from_path(&job.path).filter(|stamp| stamp.is_trusted());
        let result = stamp.and_then(|stamp| {
            let image = crate::decode_path(&job.path).ok()?;
            let thumbnail = make_thumbnail(&image, inner.slot_width, inner.slot_height)?;
            Some((thumbnail, stamp))
        });
        finish_job(&inner, job, result);
    }
}

fn finish_job(
    inner: &PoolInner,
    job: ThumbnailJob,
    result: Option<(Arc<ThumbnailImage>, FileStamp)>,
) {
    let mut state = lock_state(&inner.state);
    if state.in_flight.get(&job.path) == Some(&job.generation) {
        state.in_flight.remove(&job.path);
    }
    if state.shutdown || job.generation < state.min_valid_gen {
        return;
    }
    if let Some((thumbnail, stamp)) = result {
        state.insert_lru(job.path, thumbnail, stamp);
    }
}
