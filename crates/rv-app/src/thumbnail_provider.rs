// SPDX-License-Identifier: GPL-3.0-only
//! Lazy [`ThumbnailPool`] adapter injected into the viewer shell.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use rv_image::thumbnail::{DEFAULT_THUMBNAIL_BUDGET_BYTES, ThumbnailPool};
use rv_ui::shell::{ThumbnailFrame, ThumbnailProvider};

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
        self.pool
            .get_or_init(|| Arc::new(ThumbnailPool::new(DEFAULT_THUMBNAIL_BUDGET_BYTES)))
    }

    #[cfg(test)]
    fn is_initialized(&self) -> bool {
        self.pool.get().is_some()
    }
}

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
            rgba8: Arc::from(thumbnail.rgba8.as_slice()),
        })
    }

    fn cancel_older_than(&self, generation: u64) {
        if let Some(pool) = self.pool.get() {
            pool.cancel_older_than(generation);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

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
}
