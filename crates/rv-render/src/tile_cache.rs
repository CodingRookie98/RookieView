// SPDX-License-Identifier: GPL-3.0-only

//! Tile pyramid coordinate planning, dual-page layout splitting, 4K adaptive filter selection,
//! and bounded-memory LRU tile cache (GPU-agnostic, headless L1 testable).

use std::collections::{HashMap, VecDeque};

use rv_core::{ReadingMode, ResampleFilterKind};

use crate::tile_source::TilePixelFormat;

/// Default square tile edge in pixels (`512x512` RGBA8 = 1 MiB, RGBA16F = 2 MiB per tile).
pub const TILE_SIZE: u32 = 512;

/// Default GPU tile cache budget: 256 MiB (leaves headroom inside the 512 MiB process budget).
pub const DEFAULT_TILE_BUDGET_BYTES: usize = 256 * 1024 * 1024;

/// Physical viewport pixel threshold above which interactive frames fall back to `Bilinear`.
pub const FOUR_K_DRAFT_PIXEL_THRESHOLD: u64 = 4_000_000;

/// Unique key addressing a tile in an image's mip pyramid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TileKey {
    /// Stable identifier for the image (or animation frame).
    pub image_id: u64,
    /// Mip level (`0` = full resolution).
    pub level: u32,
    /// Horizontal tile index in this mip level.
    pub col: u32,
    /// Vertical tile index in this mip level.
    pub row: u32,
}

/// Pixel rectangle of a tile in its mip level's coordinate space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileRect {
    /// Pyramid key identifying this tile.
    pub key: TileKey,
    /// Left pixel coordinate in the mip level.
    pub x: u32,
    /// Top pixel coordinate in the mip level.
    pub y: u32,
    /// Tile width in pixels (`<= TILE_SIZE`).
    pub width: u32,
    /// Tile height in pixels (`<= TILE_SIZE`).
    pub height: u32,
}

impl TileRect {
    /// Uncompressed RGBA8 byte size of this tile.
    #[must_use]
    pub fn byte_len(&self) -> usize {
        (self.width as usize)
            .saturating_mul(self.height as usize)
            .saturating_mul(4)
    }

    /// Exact resident bytes for this tile in the given pixel format (4 B/px RGBA8 or 8 B/px RGBA16F).
    #[must_use]
    pub fn byte_len_for_format(&self, format: TilePixelFormat) -> usize {
        (self.width as usize)
            .saturating_mul(self.height as usize)
            .saturating_mul(format.bytes_per_pixel())
    }
}

/// Target viewport rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportRect {
    /// Left edge in physical viewport pixels.
    pub x: f32,
    /// Top edge in physical viewport pixels.
    pub y: f32,
    /// Width in physical viewport pixels.
    pub width: f32,
    /// Height in physical viewport pixels.
    pub height: f32,
}

/// Target page rectangles produced by [`split_dual_page_rects`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DualPageRects {
    /// Slot for the primary (current) page (left in LTR, right in RTL, full in Single).
    pub primary: ViewportRect,
    /// Slot for the paired second page in dual-page modes (`None` in `ReadingMode::Single`).
    pub secondary: Option<ViewportRect>,
}

/// Choose the coarsest mip level whose texel density is at least display pixel density.
///
/// `zoom` is display pixels per source image pixel (`1.0 = 1:1`, `0.25 = 25%`).
#[must_use]
pub fn select_mip_level(zoom: f32, max_level: u32) -> u32 {
    if !zoom.is_finite() || zoom >= 1.0 || zoom <= 0.0 {
        return 0;
    }
    let inv = (1.0 / zoom).floor();
    if !inv.is_finite() || inv <= 1.0 {
        return 0;
    }
    let inv_u32 = if inv >= u32::MAX as f32 {
        u32::MAX
    } else {
        inv as u32
    };
    inv_u32.ilog2().min(max_level)
}

/// Compute dimensions of mip `level` for a base image of `(width, height)`.
#[must_use]
pub fn mip_dimensions(width: u32, height: u32, level: u32) -> (u32, u32) {
    let shift = level.min(31);
    let w = (width >> shift).max(1);
    let h = (height >> shift).max(1);
    (w, h)
}

/// Compute the maximum useful mip level so the coarsest level fits within one tile.
#[must_use]
pub fn max_mip_level(width: u32, height: u32, tile_size: u32) -> u32 {
    let longest = width.max(height);
    if longest <= tile_size || tile_size == 0 {
        return 0;
    }
    let mut level = 0;
    let mut dim = longest;
    while dim > tile_size {
        dim = dim.div_ceil(2);
        level += 1;
    }
    level
}

/// Plan the visible tiles at `level` intersecting `visible_src_rect` in base image coordinates.
///
/// `visible_src_rect` is `(x0, y0, x1, y1)` in base (level-0) image pixels.
#[must_use]
pub fn visible_tiles(
    image_id: u64,
    base_width: u32,
    base_height: u32,
    level: u32,
    tile_size: u32,
    visible_src_rect: (f32, f32, f32, f32),
) -> Vec<TileRect> {
    if base_width == 0 || base_height == 0 || tile_size == 0 {
        return Vec::new();
    }
    let (sx0, sy0, sx1, sy1) = visible_src_rect;
    if !sx0.is_finite() || !sy0.is_finite() || !sx1.is_finite() || !sy1.is_finite() {
        return Vec::new();
    }

    let (lvl_w, lvl_h) = mip_dimensions(base_width, base_height, level);
    let scale = 1.0 / (1u64 << level.min(31)) as f32;

    let min_x = (sx0 * scale).floor().max(0.0) as u32;
    let min_y = (sy0 * scale).floor().max(0.0) as u32;
    let max_x = (sx1 * scale).ceil().clamp(0.0, lvl_w as f32) as u32;
    let max_y = (sy1 * scale).ceil().clamp(0.0, lvl_h as f32) as u32;

    if min_x >= max_x || min_y >= max_y {
        return Vec::new();
    }

    let col_start = min_x / tile_size;
    let col_end = (max_x - 1) / tile_size;
    let row_start = min_y / tile_size;
    let row_end = (max_y - 1) / tile_size;

    let capacity =
        ((col_end - col_start + 1) as usize).saturating_mul((row_end - row_start + 1) as usize);
    let mut out = Vec::with_capacity(capacity);
    for row in row_start..=row_end {
        let y = row * tile_size;
        let height = (lvl_h - y).min(tile_size);
        for col in col_start..=col_end {
            let x = col * tile_size;
            let width = (lvl_w - x).min(tile_size);
            out.push(TileRect {
                key: TileKey {
                    image_id,
                    level,
                    col,
                    row,
                },
                x,
                y,
                width,
                height,
            });
        }
    }
    out
}

/// Alias for [`visible_tiles`] preserving spike naming.
#[must_use]
pub fn plan_visible_tiles(
    image_id: u64,
    base_width: u32,
    base_height: u32,
    level: u32,
    tile_size: u32,
    visible_src_rect: (f32, f32, f32, f32),
) -> Vec<TileRect> {
    visible_tiles(
        image_id,
        base_width,
        base_height,
        level,
        tile_size,
        visible_src_rect,
    )
}

/// Split a physical viewport into single or dual-page target rectangles with a configurable gap.
#[must_use]
pub fn split_dual_page_rects(
    viewport_width: u32,
    viewport_height: u32,
    gap_px: u32,
    mode: ReadingMode,
) -> DualPageRects {
    split_dual_page_rects_for_pages(
        viewport_width,
        viewport_height,
        gap_px,
        mode,
        !matches!(mode, ReadingMode::Single),
    )
}

/// Split a physical viewport into single or dual-page target rectangles, centering `primary`
/// across the full viewport when `has_secondary` is `false` (cover or unpaired trailing page).
#[must_use]
pub fn split_dual_page_rects_for_pages(
    viewport_width: u32,
    viewport_height: u32,
    gap_px: u32,
    mode: ReadingMode,
    has_secondary: bool,
) -> DualPageRects {
    let vw = viewport_width as f32;
    let vh = viewport_height as f32;
    if matches!(mode, ReadingMode::Single) || !has_secondary {
        return DualPageRects {
            primary: ViewportRect {
                x: 0.0,
                y: 0.0,
                width: vw,
                height: vh,
            },
            secondary: None,
        };
    }

    let clamped_gap = gap_px.min(viewport_width) as f32;
    let slot_w = ((vw - clamped_gap).max(0.0)) * 0.5;
    let left = ViewportRect {
        x: 0.0,
        y: 0.0,
        width: slot_w,
        height: vh,
    };
    let right = ViewportRect {
        x: slot_w + clamped_gap,
        y: 0.0,
        width: slot_w,
        height: vh,
    };

    match mode {
        ReadingMode::Single => unreachable!("handled above"),
        ReadingMode::DualLtr { .. } => DualPageRects {
            primary: left,
            secondary: Some(right),
        },
        ReadingMode::DualRtl { .. } => DualPageRects {
            primary: right,
            secondary: Some(left),
        },
    }
}

/// Choose the active resampling filter, degrading 4K+ interactive frames to `Bilinear`
/// to hold 60fps while keeping full quality on 1080p/1440p and settled 4K frames.
#[must_use]
pub const fn effective_filter(
    target_filter: ResampleFilterKind,
    phys_width: u32,
    phys_height: u32,
    is_interacting: bool,
) -> ResampleFilterKind {
    let total_pixels = (phys_width as u64).saturating_mul(phys_height as u64);
    if is_interacting && total_pixels > FOUR_K_DRAFT_PIXEL_THRESHOLD {
        ResampleFilterKind::Bilinear
    } else {
        target_filter
    }
}

/// Telemetry snapshot for observing tile cache hit rates and memory bounds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TileCacheStats {
    /// Currently resident tiles.
    pub resident_tiles: usize,
    /// Currently resident bytes across all tiles.
    pub resident_bytes: usize,
    /// Hard maximum capacity in bytes.
    pub budget_bytes: usize,
    /// Total cache hits.
    pub hits: u64,
    /// Total cache misses.
    pub misses: u64,
    /// Total LRU evictions due to budget pressure.
    pub evictions: u64,
}

/// Strict byte-budgeted LRU cache used for resident GPU tile textures.
pub struct LruTileCache<V> {
    budget_bytes: usize,
    used_bytes: usize,
    entries: HashMap<TileKey, (V, usize)>,
    order: VecDeque<TileKey>,
    hits: u64,
    misses: u64,
    evictions: u64,
}

impl<V> Default for LruTileCache<V> {
    fn default() -> Self {
        Self::with_default_budget()
    }
}

impl<V> LruTileCache<V> {
    /// Create a new cache enforcing `budget_bytes`.
    #[must_use]
    pub fn new(budget_bytes: usize) -> Self {
        Self {
            budget_bytes,
            used_bytes: 0,
            entries: HashMap::new(),
            order: VecDeque::new(),
            hits: 0,
            misses: 0,
            evictions: 0,
        }
    }

    /// Create a new cache using [`DEFAULT_TILE_BUDGET_BYTES`] (256 MiB).
    #[must_use]
    pub fn with_default_budget() -> Self {
        Self::new(DEFAULT_TILE_BUDGET_BYTES)
    }

    /// Look up `key` and promote it to most-recently-used on hit.
    pub fn get(&mut self, key: TileKey) -> Option<&V> {
        if self.entries.contains_key(&key) {
            self.hits += 1;
            self.touch(key);
            self.entries.get(&key).map(|(val, _)| val)
        } else {
            self.misses += 1;
            None
        }
    }

    /// Insert `value` with accounted `bytes`, evicting least-recently-used entries until within budget.
    pub fn insert(&mut self, key: TileKey, value: V, bytes: usize) -> Vec<(TileKey, V)> {
        let mut evicted = Vec::new();
        if let Some((old_val, old_bytes)) = self.entries.remove(&key) {
            self.used_bytes = self.used_bytes.saturating_sub(old_bytes);
            self.remove_from_order(key);
            evicted.push((key, old_val));
        }

        while self.used_bytes.saturating_add(bytes) > self.budget_bytes {
            let Some(oldest_key) = self.order.pop_front() else {
                break;
            };
            if let Some((old_val, old_bytes)) = self.entries.remove(&oldest_key) {
                self.used_bytes = self.used_bytes.saturating_sub(old_bytes);
                self.evictions += 1;
                evicted.push((oldest_key, old_val));
            }
        }

        if bytes <= self.budget_bytes {
            self.used_bytes = self.used_bytes.saturating_add(bytes);
            self.entries.insert(key, (value, bytes));
            self.order.push_back(key);
        } else {
            evicted.push((key, value));
        }
        evicted
    }

    /// Remove all cached tiles belonging to `image_id`, returning the count removed.
    pub fn evict_image(&mut self, image_id: u64) -> usize {
        let mut removed = 0usize;
        self.entries.retain(|k, (_, bytes)| {
            if k.image_id == image_id {
                self.used_bytes = self.used_bytes.saturating_sub(*bytes);
                removed += 1;
                false
            } else {
                true
            }
        });
        if removed > 0 {
            self.order.retain(|k| k.image_id != image_id);
        }
        removed
    }

    /// Update the cache byte budget, immediately evicting LRU entries if over the new cap.
    pub fn set_budget_bytes(&mut self, budget_bytes: usize) -> Vec<(TileKey, V)> {
        self.budget_bytes = budget_bytes;
        let mut evicted = Vec::new();
        while self.used_bytes > self.budget_bytes {
            let Some(oldest_key) = self.order.pop_front() else {
                break;
            };
            if let Some((old_val, old_bytes)) = self.entries.remove(&oldest_key) {
                self.used_bytes = self.used_bytes.saturating_sub(old_bytes);
                self.evictions += 1;
                evicted.push((oldest_key, old_val));
            }
        }
        evicted
    }

    /// Drop all resident tiles without resetting lifetime counters.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.used_bytes = 0;
    }

    /// Return current cache telemetry.
    #[must_use]
    pub fn stats(&self) -> TileCacheStats {
        TileCacheStats {
            resident_tiles: self.entries.len(),
            resident_bytes: self.used_bytes,
            budget_bytes: self.budget_bytes,
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
        }
    }

    fn touch(&mut self, key: TileKey) {
        self.remove_from_order(key);
        self.order.push_back(key);
    }

    fn remove_from_order(&mut self, key: TileKey) {
        if let Some(pos) = self.order.iter().position(|k| *k == key) {
            let _ = self.order.remove(pos);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_rect_format_byte_lengths_and_lru_accounting_are_exact() {
        let rect = TileRect {
            key: TileKey {
                image_id: 1,
                level: 0,
                col: 0,
                row: 0,
            },
            x: 0,
            y: 0,
            width: 64,
            height: 32,
        };
        let rgba8_bytes = rect.byte_len_for_format(TilePixelFormat::Rgba8Unorm);
        let rgba16f_bytes = rect.byte_len_for_format(TilePixelFormat::Rgba16Float);
        assert_eq!(rgba8_bytes, 64 * 32 * 4);
        assert_eq!(rgba16f_bytes, 64 * 32 * 8);
        assert_eq!(rect.byte_len(), rgba8_bytes, "legacy helper stays RGBA8");

        // 16 bytes of budget margin: two RGBA8 tiles fit, only one RGBA16F tile fits.
        let budget = rgba8_bytes * 2;
        let mut cache = LruTileCache::new(budget);
        let mut key = rect.key;
        let _ = cache.insert(key, "a", rgba8_bytes);
        key.col = 1;
        let _ = cache.insert(key, "b", rgba8_bytes);
        assert_eq!(cache.stats().resident_tiles, 2);
        assert_eq!(cache.stats().resident_bytes, budget);
        cache.clear();
        let mut hdr_cache = LruTileCache::new(budget);
        key.col = 0;
        let _ = hdr_cache.insert(key, "a", rgba16f_bytes);
        key.col = 1;
        let evicted = hdr_cache.insert(key, "b", rgba16f_bytes);
        assert_eq!(
            evicted.len(),
            1,
            "512-byte RGBA16F tile must evict at 256-byte margin"
        );
        assert_eq!(hdr_cache.stats().resident_tiles, 1);
        assert_eq!(hdr_cache.stats().resident_bytes, rgba16f_bytes);
        assert_eq!(hdr_cache.stats().evictions, 1);
    }
}
