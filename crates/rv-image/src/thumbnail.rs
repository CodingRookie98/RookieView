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
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::thread::{self, JoinHandle};

use rv_core::{ColorInfo, DecodedImage, FormatKind, ImageError};

use crate::DecodeLimits;
use crate::prefetch::FileStamp;

/// Optional external thumbnail decoder callback (for container formats not decoded in `rv-image`, e.g. RAW).
pub type RawThumbnailDecoder =
    Arc<dyn Fn(&Path, DecodeLimits) -> Result<DecodedImage, ImageError> + Send + Sync>;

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
    pub rgba8: Arc<[u8]>,
    /// Color interpretation of `rgba8`: original decoded ColorInfo for RGBA8 sources, or the
    /// sRGB-encoded fallback color (source primaries, sRGB transfer, no original ICC) for
    /// linear Rgba16F sources converted by `to_rgba8_sdr`.
    pub color: ColorInfo,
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
    let rgba8 = image.to_rgba8_sdr();
    if rgba8.len() != source_len {
        return None;
    }
    let rgba8 = downsample_rgba8(&rgba8, image.width, image.height, width, height);
    let color = if image.as_rgba16f().is_some() {
        crate::color::srgb_encoded_fallback_color_info(&image.color)
    } else {
        image.color.clone()
    };
    Some(Arc::new(ThumbnailImage {
        width,
        height,
        rgba8: Arc::from(rgba8),
        color,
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
    epoch: u64,
    path: PathBuf,
}

#[derive(Debug)]
struct CacheEntry {
    path: PathBuf,
    thumbnail: Arc<ThumbnailImage>,
    bytes: usize,
    stamp: FileStamp,
}

const MAX_FAILED_ENTRIES: usize = 1024;

/// Result of querying a thumbnail path in the bounded pool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThumbnailLookup {
    /// No ready thumbnail and no current cached failure.
    Pending,
    /// A valid thumbnail is ready for the current file stamp.
    Ready(Arc<ThumbnailImage>),
    /// Decoding previously failed and the file stamp is unchanged.
    Failed,
}

#[derive(Debug, Clone, Copy)]
struct FailedEntry {
    stamp: Option<FileStamp>,
}

#[derive(Debug, Clone, Copy)]
enum LookupSnapshot {
    Ready(FileStamp),
    Failed(Option<FileStamp>),
}

#[derive(Debug)]
struct PoolState {
    shutdown: bool,
    min_valid_gen: u64,
    clear_epoch: u64,
    queue: VecDeque<ThumbnailJob>,
    in_flight: HashMap<PathBuf, u64>,
    lru: VecDeque<CacheEntry>,
    cached_bytes: usize,
    budget_bytes: usize,
    failed: HashMap<PathBuf, FailedEntry>,
    failed_order: VecDeque<PathBuf>,
    decode_limits: DecodeLimits,
}

impl PoolState {
    fn new(budget_bytes: usize, decode_limits: DecodeLimits) -> Self {
        Self {
            shutdown: false,
            min_valid_gen: 0,
            clear_epoch: 0,
            queue: VecDeque::new(),
            in_flight: HashMap::new(),
            lru: VecDeque::new(),
            cached_bytes: 0,
            budget_bytes,
            failed: HashMap::new(),
            failed_order: VecDeque::new(),
            decode_limits,
        }
    }

    fn evict_path(&mut self, path: &Path) {
        if let Some(pos) = self.lru.iter().position(|entry| entry.path == path)
            && let Some(entry) = self.lru.remove(pos)
        {
            self.cached_bytes = self.cached_bytes.saturating_sub(entry.bytes);
        }
    }

    fn trim_to(&mut self, max_bytes: usize) {
        while self.cached_bytes > max_bytes {
            let Some(evicted) = self.lru.pop_front() else {
                break;
            };
            self.cached_bytes = self.cached_bytes.saturating_sub(evicted.bytes);
        }
    }

    fn clear(&mut self) {
        self.clear_epoch = self.clear_epoch.wrapping_add(1);
        self.queue.clear();
        self.in_flight.clear();
        self.lru.clear();
        self.cached_bytes = 0;
        self.failed.clear();
        self.failed_order.clear();
    }

    fn remove_failed(&mut self, path: &Path) {
        if self.failed.remove(path).is_some() {
            self.failed_order.retain(|candidate| candidate != path);
        }
    }

    fn insert_failed(&mut self, path: PathBuf, entry: FailedEntry) {
        self.remove_failed(&path);
        while self.failed.len() >= MAX_FAILED_ENTRIES {
            let Some(oldest) = self.failed_order.pop_front() else {
                self.failed.clear();
                break;
            };
            self.failed.remove(&oldest);
        }
        self.failed_order.push_back(path.clone());
        self.failed.insert(path, entry);
    }

    fn insert_lru(&mut self, path: PathBuf, thumbnail: Arc<ThumbnailImage>, stamp: FileStamp) {
        self.evict_path(&path);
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

struct PoolInner {
    state: Mutex<PoolState>,
    cv: Condvar,
    slot_width: u32,
    slot_height: u32,
    raw_decoder: OnceLock<RawThumbnailDecoder>,
}

impl std::fmt::Debug for PoolInner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PoolInner")
            .field("slot_width", &self.slot_width)
            .field("slot_height", &self.slot_height)
            .field("has_raw_decoder", &self.raw_decoder.get().is_some())
            .finish()
    }
}

impl std::fmt::Debug for ThumbnailPool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ThumbnailPool")
            .field("slot_width", &self.inner.slot_width)
            .field("slot_height", &self.inner.slot_height)
            .finish()
    }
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
        Self::with_options(
            budget_bytes,
            DEFAULT_THUMBNAIL_SLOT_WIDTH,
            DEFAULT_THUMBNAIL_SLOT_HEIGHT,
            DecodeLimits::THUMBNAIL,
            None,
        )
    }

    /// Construct a pool with an explicit target slot and LRU byte cap.
    pub fn with_slot(budget_bytes: usize, slot_width: u32, slot_height: u32) -> Self {
        Self::with_options(
            budget_bytes,
            slot_width,
            slot_height,
            DecodeLimits::THUMBNAIL,
            None,
        )
    }

    /// Construct a pool with explicit decode limits and an optional per-worker initializer.
    pub fn with_options(
        budget_bytes: usize,
        slot_width: u32,
        slot_height: u32,
        decode_limits: DecodeLimits,
        worker_init: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Self {
        let inner = Arc::new(PoolInner {
            state: Mutex::new(PoolState::new(budget_bytes, decode_limits)),
            cv: Condvar::new(),
            slot_width,
            slot_height,
            raw_decoder: OnceLock::new(),
        });
        let mut workers = Vec::with_capacity(WORKER_COUNT);
        for idx in 0..WORKER_COUNT {
            let worker_inner = Arc::clone(&inner);
            let worker_init = worker_init.clone();
            if let Ok(handle) = thread::Builder::new()
                .name(format!("rv-thumb-{idx}"))
                .spawn(move || {
                    if let Some(init) = worker_init {
                        init();
                    }
                    worker_loop(worker_inner);
                })
            {
                workers.push(handle);
            }
        }
        Self { inner, workers }
    }

    /// Attach an optional out-of-process or external decoder callback for [`FormatKind::Raw`] files.
    pub fn with_raw_thumbnail_decoder(self, decoder: RawThumbnailDecoder) -> Self {
        let _ = self.inner.raw_decoder.set(decoder);
        self
    }

    /// Target slot dimensions `(width, height)` used for fitted thumbnails.
    pub fn slot_dimensions(&self) -> (u32, u32) {
        (self.inner.slot_width, self.inner.slot_height)
    }

    /// Request thumbnails for the current visible window under a monotonically increasing
    /// generation; queued jobs from older generations are discarded and stale in-flight results
    /// are dropped on completion.
    pub fn request_window(&self, generation: u64, paths: Vec<PathBuf>) {
        let snapshots = {
            let state = lock_state(&self.inner.state);
            if state.shutdown || generation < state.min_valid_gen {
                return;
            }
            let mut snapshots = HashMap::new();
            for path in &paths {
                if snapshots.contains_key(path) {
                    continue;
                }
                if let Some(entry) = state.lru.iter().find(|entry| entry.path == *path) {
                    snapshots.insert(path.clone(), LookupSnapshot::Ready(entry.stamp));
                } else if let Some(entry) = state.failed.get(path) {
                    snapshots.insert(path.clone(), LookupSnapshot::Failed(entry.stamp));
                }
            }
            snapshots
        };
        let current_stamps: HashMap<PathBuf, Option<FileStamp>> = snapshots
            .keys()
            .map(|path| (path.clone(), FileStamp::from_path(path)))
            .collect();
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
            let should_enqueue = match snapshots.get(&path).copied() {
                Some(LookupSnapshot::Ready(cached_stamp)) => {
                    if let Some(pos) = state.lru.iter().position(|entry| entry.path == path) {
                        if state.lru.get(pos).map(|entry| entry.stamp) != Some(cached_stamp) {
                            false
                        } else {
                            let current = current_stamps.get(&path).copied().flatten();
                            if cached_stamp.matches(current) {
                                if let Some(entry) = state.lru.remove(pos) {
                                    state.lru.push_back(entry);
                                }
                                false
                            } else {
                                state.evict_path(&path);
                                true
                            }
                        }
                    } else {
                        !state.failed.contains_key(&path)
                            && !state.lru.iter().any(|entry| entry.path == path)
                    }
                }
                Some(LookupSnapshot::Failed(cached_stamp)) => {
                    if let Some(entry_stamp) = state.failed.get(&path).map(|entry| entry.stamp) {
                        if entry_stamp != cached_stamp {
                            false
                        } else {
                            let current = current_stamps.get(&path).copied().flatten();
                            let still_failed = match cached_stamp {
                                Some(stamp) => stamp.matches(current),
                                None => current.is_none(),
                            };
                            if still_failed {
                                false
                            } else {
                                state.remove_failed(&path);
                                true
                            }
                        }
                    } else {
                        !state.lru.iter().any(|entry| entry.path == path)
                    }
                }
                None => {
                    !state.failed.contains_key(&path)
                        && !state.lru.iter().any(|entry| entry.path == path)
                }
            };
            if !should_enqueue {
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
            let epoch = state.clear_epoch;
            state.queue.push_back(ThumbnailJob {
                generation,
                epoch,
                path,
            });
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
        let cached_stamp = {
            let state = lock_state(&self.inner.state);
            state
                .lru
                .iter()
                .find(|entry| entry.path == path)
                .map(|entry| entry.stamp)?
        };
        let current = FileStamp::from_path(path);
        let mut state = lock_state(&self.inner.state);
        let pos = state.lru.iter().position(|entry| entry.path == path)?;
        if state.lru.get(pos).map(|entry| entry.stamp) != Some(cached_stamp) {
            return None;
        }
        if !cached_stamp.matches(current) {
            state.evict_path(path);
            return None;
        }
        let entry = state.lru.remove(pos)?;
        let thumbnail = Arc::clone(&entry.thumbnail);
        state.lru.push_back(entry);
        Some(thumbnail)
    }

    /// Return the ready, failed, or pending state for `path` after a lock-free file stamp check.
    pub fn get_outcome(&self, path: &Path) -> ThumbnailLookup {
        let snapshot = {
            let state = lock_state(&self.inner.state);
            if let Some(entry) = state.lru.iter().find(|entry| entry.path == path) {
                Some(LookupSnapshot::Ready(entry.stamp))
            } else {
                state
                    .failed
                    .get(path)
                    .map(|entry| LookupSnapshot::Failed(entry.stamp))
            }
        };
        let Some(snapshot) = snapshot else {
            return ThumbnailLookup::Pending;
        };
        let current = FileStamp::from_path(path);
        let mut state = lock_state(&self.inner.state);
        match snapshot {
            LookupSnapshot::Ready(cached_stamp) => {
                let Some(pos) = state.lru.iter().position(|entry| entry.path == path) else {
                    return ThumbnailLookup::Pending;
                };
                if state.lru.get(pos).map(|entry| entry.stamp) != Some(cached_stamp) {
                    return ThumbnailLookup::Pending;
                }
                if !cached_stamp.matches(current) {
                    state.evict_path(path);
                    return ThumbnailLookup::Pending;
                }
                let Some(entry) = state.lru.remove(pos) else {
                    return ThumbnailLookup::Pending;
                };
                let thumbnail = Arc::clone(&entry.thumbnail);
                state.lru.push_back(entry);
                ThumbnailLookup::Ready(thumbnail)
            }
            LookupSnapshot::Failed(cached_stamp) => {
                let Some(entry_stamp) = state.failed.get(path).map(|entry| entry.stamp) else {
                    return ThumbnailLookup::Pending;
                };
                if entry_stamp != cached_stamp {
                    return ThumbnailLookup::Pending;
                }
                let still_failed = match cached_stamp {
                    Some(stamp) => stamp.matches(current),
                    None => current.is_none(),
                };
                if still_failed {
                    return ThumbnailLookup::Failed;
                }
                state.remove_failed(path);
                ThumbnailLookup::Pending
            }
        }
    }

    /// Evict least-recently-used thumbnails until at most `max_bytes` of RGBA8 pixels remain
    /// cached. The pool's decode budget is unchanged, so later requests can refill the cache.
    pub fn trim_to(&self, max_bytes: usize) {
        lock_state(&self.inner.state).trim_to(max_bytes);
    }

    /// Drop every cached thumbnail and cancel queued or in-flight work so cleared entries
    /// cannot be repopulated by a stale decode.
    pub fn clear(&self) {
        lock_state(&self.inner.state).clear();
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
        let decode_limits = lock_state(&inner.state).decode_limits;
        let initial_stamp = FileStamp::from_path(&job.path);
        let stamp = initial_stamp.filter(|stamp| stamp.is_trusted());
        let result = stamp.and_then(|stamp| {
            let image = if FormatKind::from_path(&job.path) == Some(FormatKind::Raw)
                && let Some(raw_decoder) = inner.raw_decoder.get()
            {
                raw_decoder(&job.path, decode_limits).ok()?
            } else {
                crate::decode_path_with_limits(&job.path, decode_limits).ok()?
            };
            let thumbnail = make_thumbnail(&image, inner.slot_width, inner.slot_height)?;
            Some((thumbnail, stamp))
        });
        let post_stamp = FileStamp::from_path(&job.path);
        finish_job(&inner, job, result, initial_stamp, post_stamp);
    }
}

fn finish_job(
    inner: &PoolInner,
    job: ThumbnailJob,
    result: Option<(Arc<ThumbnailImage>, FileStamp)>,
    initial_stamp: Option<FileStamp>,
    post_stamp: Option<FileStamp>,
) {
    let mut state = lock_state(&inner.state);
    if job.epoch == state.clear_epoch && state.in_flight.get(&job.path) == Some(&job.generation) {
        state.in_flight.remove(&job.path);
    }
    if state.shutdown || job.generation < state.min_valid_gen || job.epoch != state.clear_epoch {
        return;
    }
    match result {
        Some((thumbnail, stamp)) => {
            if stamp.matches(post_stamp) {
                state.remove_failed(&job.path);
                state.insert_lru(job.path, thumbnail, stamp);
            }
        }
        None => {
            state.evict_path(&job.path);
            state.remove_failed(&job.path);
            if initial_stamp == post_stamp {
                match post_stamp {
                    None => state.insert_failed(job.path, FailedEntry { stamp: None }),
                    Some(stamp) if stamp.is_trusted() => {
                        state.insert_failed(job.path, FailedEntry { stamp: Some(stamp) })
                    }
                    Some(_) => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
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
}
