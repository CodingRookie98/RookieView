// SPDX-License-Identifier: GPL-3.0-only
//! Bounded 2-thread background image prefetch pool with strict LRU byte budget.

use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::SystemTime;

use rv_core::DecodedImage;

/// Default memory budget for [`PrefetchPool`]: 192 MiB.
pub const DEFAULT_PREFETCH_BUDGET_BYTES: usize = 192 * 1024 * 1024;

const WORKER_COUNT: usize = 2;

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
struct FileStamp {
    len: u64,
    modified: Option<SystemTime>,
}

impl FileStamp {
    fn from_path(path: &Path) -> Option<Self> {
        fs::metadata(path).ok().map(|meta| Self {
            len: meta.len(),
            modified: meta.modified().ok(),
        })
    }
}

#[derive(Debug)]
struct PoolState {
    shutdown: bool,
    min_valid_gen: u64,
    queue: VecDeque<PrefetchJob>,
    in_flight: HashSet<PathBuf>,
    lru: VecDeque<CacheEntry>,
    cached_bytes: usize,
    budget_bytes: usize,
    latest_generation: u64,
}

impl PoolState {
    fn new(budget_bytes: usize) -> Self {
        Self {
            shutdown: false,
            min_valid_gen: 0,
            queue: VecDeque::new(),
            in_flight: HashSet::new(),
            lru: VecDeque::new(),
            cached_bytes: 0,
            budget_bytes,
            latest_generation: 0,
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
            .is_some_and(|entry| current.is_some_and(|stamp| stamp == entry.stamp));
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

    fn enqueue_retry(&mut self, path: PathBuf) -> bool {
        if self.shutdown
            || self.in_flight.contains(&path)
            || self.queue.iter().any(|job| job.path == path)
        {
            return false;
        }
        let generation = self.latest_generation.max(self.min_valid_gen);
        self.queue.push_back(PrefetchJob { generation, path });
        true
    }

    fn take_ready(&mut self, path: &Path) -> (Option<Arc<DecodedImage>>, bool) {
        let Some(pos) = self.lru.iter().position(|entry| entry.path == path) else {
            return (None, false);
        };
        let Some(entry) = self.lru.remove(pos) else {
            return (None, false);
        };
        self.cached_bytes = self.cached_bytes.saturating_sub(entry.bytes);
        let matches = FileStamp::from_path(path).is_some_and(|stamp| stamp == entry.stamp);
        if matches {
            (Some(entry.image), false)
        } else {
            (None, self.enqueue_retry(path.to_path_buf()))
        }
    }

    fn insert_lru(&mut self, path: PathBuf, image: Arc<DecodedImage>, stamp: FileStamp) -> bool {
        if FileStamp::from_path(&path) != Some(stamp) {
            self.evict_path(&path);
            return self.enqueue_retry(path);
        }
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
            if state.touch_lru(&path) || state.in_flight.contains(&path) {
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
        let job = {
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
                    state.in_flight.insert(job.path.clone());
                    break job;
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
            state.in_flight.remove(&job.path);
            if state.shutdown || job.generation < state.min_valid_gen {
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
