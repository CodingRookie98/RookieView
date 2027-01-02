// SPDX-License-Identifier: GPL-3.0-only
//! Bounded process-wide solid-block cache for the pure-Rust 7Z backend.

use std::collections::HashMap;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use rv_core::document_ref::{ArchiveEntryId, ArchiveLimits};

/// Bounded, per-archive solid-block cache shared by sequential member reads.
///
/// A solid 7Z block must be decoded as one ordered stream; caching the decoded members of a
/// block (keyed by archive identity + block index) lets sequential `read_entry_bytes` calls
/// for images in the same block reuse one scan instead of re-decoding the block each time.
/// The total cache is capped by `ArchiveLimits::max_solid_cache_bytes`; when a block exceeds
/// the budget it is simply not cached (never an error).
/// Decoded members of one solid block: `(absolute_file_index, decompressed_bytes)`.
pub(crate) type SolidBlockPayload = Arc<Vec<(usize, Vec<u8>)>>;

#[derive(Debug, Default)]
pub(crate) struct SolidBlockCache {
    inner: Mutex<HashMap<SolidCacheKey, SolidBlockPayload>>,
    bytes: AtomicU64,
    scans: AtomicU64,
    scans_by_archive: Mutex<HashMap<PathBuf, u64>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct SolidCacheKey {
    archive: PathBuf,
    nested_chain: Vec<ArchiveEntryId>,
    block_index: usize,
    password_tag: u64,
    limits_tag: u64,
}

static SOLID_CACHE: OnceLock<SolidBlockCache> = OnceLock::new();

/// Process-wide solid block cache used by the built-in 7Z backend.
pub(crate) fn solid_block_cache() -> &'static SolidBlockCache {
    SOLID_CACHE.get_or_init(SolidBlockCache::default)
}

/// Number of solid-block decodes performed by the built-in 7Z backend (cache misses).
///
/// Exposed for integration tests to prove that sequential reads of members in the same solid
/// block perform exactly one scan.
pub fn solid_block_scan_count() -> u64 {
    solid_block_cache().scan_count()
}

/// Drop all cached solid blocks (used by tests to isolate fixtures).
pub fn reset_solid_block_cache() {
    solid_block_cache().clear();
}

/// Number of solid-block decodes performed for messages of one container (cache misses).
///
/// Keyed by archive path so parallel reads of other archives do not perturb a test's count.
pub fn solid_block_scan_count_for(archive_path: &Path) -> u64 {
    solid_block_cache().scan_count_for(archive_path)
}

impl SolidBlockCache {
    /// Record one decoded block scan for a container path.
    pub fn record_scan(&self, archive_path: &Path) {
        self.scans.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut map) = self.scans_by_archive.lock() {
            let entry = map.entry(archive_path.to_path_buf()).or_insert(0);
            *entry = entry.saturating_add(1);
        }
    }

    /// Number of decoded block scans for one container path.
    pub fn scan_count_for(&self, archive_path: &Path) -> u64 {
        self.scans_by_archive
            .lock()
            .ok()
            .and_then(|map| map.get(archive_path).copied())
            .unwrap_or(0)
    }
}

impl SolidBlockCache {
    /// Number of block decodes performed for cache misses (observable for tests).
    pub fn scan_count(&self) -> u64 {
        self.scans.load(Ordering::Acquire)
    }

    /// Drop all cached solid blocks (tests can reset between fixtures).
    pub fn clear(&self) {
        if let Ok(mut map) = self.inner.lock() {
            map.clear();
        }
        self.bytes.store(0, Ordering::Release);
    }

    /// Look up a decoded block by key.
    pub fn get(&self, key: &SolidCacheKey) -> Option<SolidBlockPayload> {
        let map = self.inner.lock().ok()?;
        map.get(key).cloned()
    }

    /// Insert a decoded block under `key` if it fits the remaining byte budget.
    ///
    /// Returns `true` when the block was cached.
    pub fn insert(&self, key: SolidCacheKey, block: SolidBlockPayload, budget: u64) -> bool {
        let size = block_bytes(&block);
        if size == 0 || size > budget {
            return false;
        }
        let Ok(mut map) = self.inner.lock() else {
            return false;
        };
        // Replace an existing block for the same key and account for the freed bytes.
        let mut total = block_bytes_total(&map);
        if let Some(old) = map.remove(&key) {
            total = total.saturating_sub(block_bytes(&old));
        }
        // Bounded eviction: drop cached blocks (oldest-ordered by key to stay deterministic)
        // until the new block fits within `budget`.
        if total.saturating_add(size) > budget {
            let mut keys: Vec<SolidCacheKey> = map.keys().cloned().collect();
            keys.sort_by(|a, b| {
                b.archive
                    .cmp(&a.archive)
                    .then(b.block_index.cmp(&a.block_index))
            });
            for evict in keys {
                if total.saturating_add(size) <= budget {
                    break;
                }
                if let Some(removed) = map.remove(&evict) {
                    total = total.saturating_sub(block_bytes(&removed));
                }
            }
        }
        if total.saturating_add(size) > budget {
            self.bytes.store(total, Ordering::Release);
            return false;
        }
        map.insert(key, block);
        total = total.saturating_add(size);
        self.bytes.store(total, Ordering::Release);
        true
    }
}

fn block_bytes(block: &[(usize, Vec<u8>)]) -> u64 {
    block.iter().fold(0u64, |acc, (_, bytes)| {
        acc.saturating_add(bytes.len() as u64)
    })
}

fn block_bytes_total(map: &HashMap<SolidCacheKey, SolidBlockPayload>) -> u64 {
    map.values()
        .fold(0u64, |acc, block| acc.saturating_add(block_bytes(block)))
}

/// Compute a stable, non-reversible password tag so cached blocks never get confused across
/// different passwords without storing the secret itself.
fn password_tag(password: Option<&[u8]>) -> u64 {
    static TAG_HASHER: OnceLock<RandomState> = OnceLock::new();
    let state = TAG_HASHER.get_or_init(RandomState::new);
    let bytes = password.unwrap_or(&[]);
    state.hash_one((password.is_some(), bytes.len(), bytes))
}

fn limits_tag(limits: &ArchiveLimits) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for value in [
        limits.max_member_bytes,
        limits.max_total_session_bytes,
        limits.max_compression_ratio,
        limits.max_solid_cache_bytes,
    ] {
        hash ^= value;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Build the cache key for one solid block; `archive_path`/`nested_chain` identify the archive
/// and the password/limits tags keep entries from different callers isolated.
pub(crate) fn solid_cache_key(
    archive_path: &Path,
    nested_chain: &[ArchiveEntryId],
    block_index: usize,
    password: Option<&[u8]>,
    limits: &ArchiveLimits,
) -> SolidCacheKey {
    SolidCacheKey {
        archive: archive_path.to_path_buf(),
        nested_chain: nested_chain.to_vec(),
        block_index,
        password_tag: password_tag(password),
        limits_tag: limits_tag(limits),
    }
}
