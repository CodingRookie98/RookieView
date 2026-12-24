// SPDX-License-Identifier: GPL-3.0-only
//! Lazy [`ThumbnailPool`] adapter injected into the viewer shell.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use rv_image::DecodeLimits;
use rv_image::thumbnail::{
    DEFAULT_THUMBNAIL_BUDGET_BYTES, DEFAULT_THUMBNAIL_SLOT_HEIGHT, DEFAULT_THUMBNAIL_SLOT_WIDTH,
    ThumbnailLookup, ThumbnailPool,
};
use rv_ui::shell::{ThumbnailFrame, ThumbnailOutcome, ThumbnailProvider};

/// Lazily constructs the bounded thumbnail pool on the first filmstrip request.
pub(crate) struct LazyAppThumbnailPool {
    pool: OnceLock<Arc<ThumbnailPool>>,
}

impl LazyAppThumbnailPool {
    pub(crate) fn new() -> Self {
        Self {
            pool: OnceLock::new(),
        }
    }

    fn get_or_init(&self) -> &Arc<ThumbnailPool> {
        self.pool.get_or_init(|| {
            Arc::new(ThumbnailPool::with_options(
                DEFAULT_THUMBNAIL_BUDGET_BYTES,
                DEFAULT_THUMBNAIL_SLOT_WIDTH,
                DEFAULT_THUMBNAIL_SLOT_HEIGHT,
                DecodeLimits::THUMBNAIL,
                Some(Arc::new(lower_current_thread_priority)),
            ))
        })
    }

    #[cfg(test)]
    fn is_initialized(&self) -> bool {
        self.pool.get().is_some()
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
        Some(ThumbnailFrame {
            width: thumbnail.width,
            height: thumbnail.height,
            rgba8: Arc::clone(&thumbnail.rgba8),
        })
    }

    fn get_outcome(&self, path: &Path) -> ThumbnailOutcome {
        let Some(pool) = self.pool.get() else {
            return ThumbnailOutcome::Pending;
        };
        match pool.get_outcome(path) {
            ThumbnailLookup::Pending => ThumbnailOutcome::Pending,
            ThumbnailLookup::Ready(thumbnail) => ThumbnailOutcome::Ready(ThumbnailFrame {
                width: thumbnail.width,
                height: thumbnail.height,
                rgba8: Arc::clone(&thumbnail.rgba8),
            }),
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
}
