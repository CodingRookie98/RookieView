// SPDX-License-Identifier: GPL-3.0-only
//! Bounded 2-thread background image prefetch pool with strict LRU byte budget.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::SystemTime;

use rv_core::DecodedImage;

/// Default memory budget for [`PrefetchPool`]: 192 MiB.
pub const DEFAULT_PREFETCH_BUDGET_BYTES: usize = 192 * 1024 * 1024;

const WORKER_COUNT: usize = 2;
const MAX_RETRIES_PER_REQUEST: u32 = 1;

#[derive(Debug)]
struct PrefetchJob {
    generation: u64,
    path: PathBuf,
}

#[derive(Debug)]
struct CacheEntry {
    path: PathBuf,
    image: Arc<DecodedImage>,
    bytes: usize,
    stamp: FileStamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileStamp {
    len: u64,
    modified: Option<SystemTime>,
}

impl FileStamp {
    pub(crate) fn from_path(path: &Path) -> Option<Self> {
        fs::metadata(path).ok().map(|meta| Self {
            len: meta.len(),
            modified: meta.modified().ok(),
        })
    }

    pub(crate) fn is_trusted(self) -> bool {
        self.modified.is_some()
    }

    pub(crate) fn matches(self, current: Option<Self>) -> bool {
        self.is_trusted() && current == Some(self)
    }
}

#[derive(Debug)]
struct PoolState {
    shutdown: bool,
    min_valid_gen: u64,
    queue: VecDeque<PrefetchJob>,
    in_flight: HashMap<PathBuf, u64>,
    lru: VecDeque<CacheEntry>,
    cached_bytes: usize,
    budget_bytes: usize,
    latest_generation: u64,
    clear_epoch: u64,
    retry_counts: HashMap<PathBuf, u32>,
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
            latest_generation: 0,
            clear_epoch: 0,
            retry_counts: HashMap::new(),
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

    fn evict_path(&mut self, path: &Path) {
        if let Some(pos) = self.lru.iter().position(|entry| entry.path == path)
            && let Some(entry) = self.lru.remove(pos)
        {
            self.cached_bytes = self.cached_bytes.saturating_sub(entry.bytes);
        }
    }

    fn clear(&mut self) {
        self.clear_epoch = self.clear_epoch.wrapping_add(1);
        self.queue.clear();
        self.in_flight.clear();
        self.lru.clear();
        self.cached_bytes = 0;
        self.retry_counts.clear();
    }

    fn enqueue_retry(&mut self, path: PathBuf) -> bool {
        if self.shutdown
            || self.in_flight.contains_key(&path)
            || self.queue.iter().any(|job| job.path == path)
        {
            return false;
        }
        let attempts = self.retry_counts.get(&path).copied().unwrap_or(0);
        if attempts >= MAX_RETRIES_PER_REQUEST {
            self.retry_counts.remove(&path);
            return false;
        }
        self.retry_counts.insert(path.clone(), attempts + 1);
        let generation = self.latest_generation.max(self.min_valid_gen);
        self.queue.push_back(PrefetchJob { generation, path });
        true
    }

    fn reset_retry_budget(&mut self, path: &Path) {
        self.retry_counts.remove(path);
    }

    fn take_ready(&mut self, path: &Path) -> (Option<Arc<DecodedImage>>, bool) {
        let Some(pos) = self.lru.iter().position(|entry| entry.path == path) else {
            return (None, false);
        };
        let Some(entry) = self.lru.remove(pos) else {
            return (None, false);
        };
        self.cached_bytes = self.cached_bytes.saturating_sub(entry.bytes);
        let matches = entry.stamp.matches(FileStamp::from_path(path));
        if matches {
            self.retry_counts.remove(path);
            (Some(entry.image), false)
        } else {
            (None, self.enqueue_retry(path.to_path_buf()))
        }
    }

    fn insert_lru(&mut self, path: PathBuf, image: Arc<DecodedImage>, stamp: FileStamp) -> bool {
        if !stamp.matches(FileStamp::from_path(&path)) {
            self.evict_path(&path);
            return self.enqueue_retry(path);
        }
        self.retry_counts.remove(&path);
        let bytes = image.rgba8.len();
        if bytes > self.budget_bytes || self.budget_bytes == 0 {
            return false;
        }
        self.evict_path(&path);
        while self.cached_bytes.saturating_add(bytes) > self.budget_bytes {
            let Some(evicted) = self.lru.pop_front() else {
                break;
            };
            self.cached_bytes = self.cached_bytes.saturating_sub(evicted.bytes);
        }
        self.cached_bytes = self.cached_bytes.saturating_add(bytes);
        self.lru.push_back(CacheEntry {
            path,
            image,
            bytes,
            stamp,
        });
        false
    }
}

struct PoolInner {
    state: Mutex<PoolState>,
    cv: Condvar,
}

/// Bounded 2-thread background prefetch pool with generation cancellation and LRU byte budget.
pub struct PrefetchPool {
    inner: Arc<PoolInner>,
    workers: Vec<JoinHandle<()>>,
}

impl Default for PrefetchPool {
    fn default() -> Self {
        Self::new(DEFAULT_PREFETCH_BUDGET_BYTES)
    }
}

impl PrefetchPool {
    /// Construct a new [`PrefetchPool`] capped at `budget_bytes` of cached RGBA8 pixel buffers.
    pub fn new(budget_bytes: usize) -> Self {
        let inner = Arc::new(PoolInner {
            state: Mutex::new(PoolState::new(budget_bytes)),
            cv: Condvar::new(),
        });
        let mut workers = Vec::with_capacity(WORKER_COUNT);
        for idx in 0..WORKER_COUNT {
            let worker_inner = Arc::clone(&inner);
            if let Ok(handle) = thread::Builder::new()
                .name(format!("rv-prefetch-{idx}"))
                .spawn(move || worker_loop(worker_inner))
            {
                workers.push(handle);
            }
        }
        Self { inner, workers }
    }

    /// Enqueue neighbor image paths for background decoding under `generation`.
    pub fn request_neighbors(&self, generation: u64, paths: Vec<PathBuf>) {
        let mut state = match self.inner.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if state.shutdown || generation < state.min_valid_gen {
            return;
        }
        state.latest_generation = state.latest_generation.max(generation);
        let mut queued_any = false;
        for path in paths {
            state.reset_retry_budget(&path);
            if state.touch_lru(&path) || state.in_flight.contains_key(&path) {
                continue;
            }
            if let Some(existing) = state.queue.iter_mut().find(|job| job.path == path) {
                if existing.generation < generation {
                    existing.generation = generation;
                }
                continue;
            }
            state.queue.push_back(PrefetchJob { generation, path });
            queued_any = true;
        }
        if queued_any {
            self.inner.cv.notify_all();
        }
    }

    /// Take a prefetched [`DecodedImage`] if already decoded and resident in cache.
    pub fn take_if_ready(&self, path: &Path) -> Option<Arc<DecodedImage>> {
        let mut state = match self.inner.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let (image, requeued) = state.take_ready(path);
        drop(state);
        if requeued {
            self.inner.cv.notify_all();
        }
        image
    }

    /// Drop every cached prefetched image and cancel queued or in-flight work so stale
    /// directory decodes cannot repopulate the cache after it was cleared.
    pub fn clear(&self) {
        let mut state = match self.inner.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.clear();
    }

    /// Cancel all queued or in-flight prefetch jobs older than `generation`.
    pub fn cancel_older_than(&self, generation: u64) {
        let mut state = match self.inner.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if generation > state.min_valid_gen {
            state.min_valid_gen = generation;
            state.latest_generation = state.latest_generation.max(generation);
            state.queue.retain(|job| job.generation >= generation);
        }
    }

    /// Total RGBA8 pixel bytes currently resident in the prefetch cache.
    pub fn cached_bytes(&self) -> usize {
        let state = match self.inner.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.cached_bytes
    }

    /// Number of decoded images currently resident in the prefetch cache.
    pub fn cached_count(&self) -> usize {
        let state = match self.inner.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.lru.len()
    }
}

impl Drop for PrefetchPool {
    fn drop(&mut self) {
        {
            let mut state = match self.inner.state.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            state.shutdown = true;
            state.queue.clear();
            self.inner.cv.notify_all();
        }
        for handle in self.workers.drain(..) {
            let _ = handle.join();
        }
    }
}

fn worker_loop(inner: Arc<PoolInner>) {
    loop {
        let (job, epoch) = {
            let mut state = match inner.state.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            loop {
                if state.shutdown {
                    return;
                }
                if let Some(job) = state.queue.pop_front() {
                    if job.generation < state.min_valid_gen {
                        continue;
                    }
                    let epoch = state.clear_epoch;
                    state.in_flight.insert(job.path.clone(), epoch);
                    break (job, epoch);
                }
                state = match inner.cv.wait(state) {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
            }
        };

        let stamp_before = FileStamp::from_path(&job.path);
        let decoded = crate::decode_path(&job.path);
        let mut requeued = false;
        {
            let mut state = match inner.state.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            if state.in_flight.get(&job.path) == Some(&epoch) {
                state.in_flight.remove(&job.path);
            }
            if state.shutdown || job.generation < state.min_valid_gen || state.clear_epoch != epoch
            {
                continue;
            }
            if let Ok(image) = decoded
                && let Some(stamp) = stamp_before
            {
                requeued = state.insert_lru(job.path, Arc::new(image), stamp);
            }
        }
        if requeued {
            inner.cv.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rv_core::FormatKind;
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
                "rookieview-prefetch-pool-{label}-{}-{id}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create prefetch test temp dir");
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
            .expect("encode prefetch test png");
        fs::write(path, bytes.into_inner()).expect("write prefetch test png");
    }

    fn wait_until_cached(pool: &PrefetchPool, expected: usize) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while pool.cached_count() < expected {
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {expected} cached prefetch image(s)"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn clear_drops_cached_images_and_pool_decodes_again() {
        let dir = TempDir::new("clear");
        let path = dir.path("prefetch-clear.png");
        write_png(&path, 8, 8, [10, 20, 30, 255]);
        let pool = PrefetchPool::new(1024 * 1024);
        pool.request_neighbors(1, vec![path.clone()]);
        wait_until_cached(&pool, 1);
        assert!(pool.cached_bytes() > 0);

        pool.clear();
        assert_eq!(pool.cached_bytes(), 0);
        assert_eq!(pool.cached_count(), 0);
        assert!(pool.take_if_ready(&path).is_none());

        pool.request_neighbors(2, vec![path.clone()]);
        wait_until_cached(&pool, 1);
        assert!(pool.take_if_ready(&path).is_some());
    }

    #[test]
    fn clear_resets_pool_state_and_advances_clear_epoch() {
        let mut state = PoolState::new(1024);
        state.lru.push_back(CacheEntry {
            path: PathBuf::from("cached.png"),
            image: test_image(),
            bytes: 4,
            stamp: FileStamp {
                len: 4,
                modified: Some(SystemTime::UNIX_EPOCH),
            },
        });
        state.cached_bytes = 4;
        state.queue.push_back(PrefetchJob {
            generation: 3,
            path: PathBuf::from("queued.png"),
        });
        state.in_flight.insert(PathBuf::from("running.png"), 0);
        state.retry_counts.insert(PathBuf::from("retry.png"), 1);
        let epoch_before = state.clear_epoch;

        state.clear();
        assert_eq!(state.cached_bytes, 0);
        assert!(state.lru.is_empty());
        assert!(state.queue.is_empty());
        assert!(state.in_flight.is_empty());
        assert!(state.retry_counts.is_empty());
        assert_eq!(state.clear_epoch, epoch_before.wrapping_add(1));
    }

    fn test_image() -> Arc<DecodedImage> {
        Arc::new(DecodedImage {
            width: 1,
            height: 1,
            rgba8: vec![0, 0, 0, 255],
            format: FormatKind::Png,
        })
    }

    #[test]
    fn enqueue_retry_caps_consecutive_retries_until_next_request() {
        let mut state = PoolState::new(1024);
        state.latest_generation = 9;
        let path = PathBuf::from("changing.png");

        assert!(state.enqueue_retry(path.clone()), "first retry is allowed");
        let retry = state.queue.pop_front().expect("retry job queued");
        assert_eq!(retry.path, path);
        assert_eq!(retry.generation, 9);

        assert!(
            !state.enqueue_retry(path.clone()),
            "consecutive retries beyond the per-round cap must be dropped"
        );
        assert!(state.queue.is_empty());
        assert!(!state.in_flight.contains_key(&path));

        state.reset_retry_budget(&path);
        assert!(
            state.enqueue_retry(path.clone()),
            "a later request restores the retry budget"
        );
        assert_eq!(state.queue.len(), 1);
    }

    #[test]
    fn untrusted_file_stamp_without_modified_is_never_trusted_or_cached() {
        let untrusted = FileStamp {
            len: 12,
            modified: None,
        };
        assert!(!untrusted.is_trusted());
        assert!(!untrusted.matches(Some(untrusted)));
        assert!(!untrusted.matches(None));
        let trusted = FileStamp {
            len: 12,
            modified: Some(SystemTime::UNIX_EPOCH),
        };
        assert!(trusted.is_trusted());
        assert!(trusted.matches(Some(trusted)));

        let mut state = PoolState::new(1024);
        let path = PathBuf::from("stamp-less.png");
        let requeued = state.insert_lru(path.clone(), test_image(), untrusted);
        assert!(requeued);
        assert!(state.lru.is_empty(), "untrusted stamp must not write cache");
        assert_eq!(state.cached_bytes, 0);
        assert!(state.queue.iter().any(|job| job.path == path));
    }

    #[test]
    fn take_ready_rejects_untrusted_cached_stamp() {
        let mut state = PoolState::new(1024);
        let path = PathBuf::from("stamp-less-cached.png");
        let stamp = FileStamp {
            len: 4,
            modified: None,
        };
        state.lru.push_back(CacheEntry {
            path: path.clone(),
            image: test_image(),
            bytes: 4,
            stamp,
        });
        state.cached_bytes = 4;

        let (taken, requeued) = state.take_ready(&path);
        assert!(taken.is_none());
        assert!(requeued);
        assert!(state.lru.is_empty());
        assert_eq!(state.cached_bytes, 0);
    }
}
