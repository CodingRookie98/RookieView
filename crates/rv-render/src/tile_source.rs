// SPDX-License-Identifier: GPL-3.0-only

//! Tile pixel source trait and CPU/procedural helpers for on-demand GPU upload.

use crate::tile_cache::TileRect;

/// Source tile pixel provider callback interface for on-demand tile upload.
pub trait TilePixelSource {
    /// Fill RGBA8 pixels for `rect` at `rect.key.level` into `dst` (`width * height * 4` bytes).
    fn read_tile_rgba8(&self, rect: TileRect, dst: &mut Vec<u8>);
}

/// Helper tile source wrapping a flat RGBA8 image with on-demand mip subsampling.
pub struct FlatRgbaTileSource {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Tightly packed RGBA8 pixel buffer.
    pub rgba8: Vec<u8>,
}

impl TilePixelSource for FlatRgbaTileSource {
    fn read_tile_rgba8(&self, rect: TileRect, dst: &mut Vec<u8>) {
        let step = 1u32 << rect.key.level.min(10);
        dst.clear();
        dst.reserve(rect.byte_len());
        for ty in 0..rect.height {
            let sy = ((rect.y + ty) * step).min(self.height.saturating_sub(1));
            let row_base = (sy as usize) * (self.width as usize) * 4;
            for tx in 0..rect.width {
                let sx = ((rect.x + tx) * step).min(self.width.saturating_sub(1));
                let idx = row_base + (sx as usize) * 4;
                if let Some(pixel) = self.rgba8.get(idx..idx + 4) {
                    dst.extend_from_slice(pixel);
                } else {
                    dst.extend_from_slice(&[0, 0, 0, 0]);
                }
            }
        }
    }
}

/// Procedural virtual tile source for huge-image memory-bounded tests without allocating a full buffer.
pub struct ProceduralTileSource {
    /// Deterministic seed offset for tile colors.
    pub seed: u32,
}

impl TilePixelSource for ProceduralTileSource {
    fn read_tile_rgba8(&self, rect: TileRect, dst: &mut Vec<u8>) {
        dst.clear();
        dst.reserve(rect.byte_len());
        let phase = self.seed.wrapping_mul(17);
        for ty in 0..rect.height {
            let gy = rect.y + ty;
            for tx in 0..rect.width {
                let gx = rect.x + tx;
                let r = ((gx.wrapping_add(phase)) & 0xff) as u8;
                let g = ((gy.wrapping_add(phase >> 1)) & 0xff) as u8;
                let b = (((gx ^ gy).wrapping_add(rect.key.level * 41)) & 0xff) as u8;
                dst.extend_from_slice(&[r, g, b, 255]);
            }
        }
    }
}
