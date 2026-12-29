// SPDX-License-Identifier: GPL-3.0-only

//! Cross-platform `wgpu` rendering engine for RookieView.
//!
//! v0.3.0 uploads sRGB `Rgba8Unorm` (4 B/px) and linear `Rgba16Float` (8 B/px) tiles,
//! renders through the linear-light WGSL pipeline (spatial filters, ImageAdjustments, HDR
//! tone mapping and the reserved OutputColorSpace seam), and keeps the identity SDR fast
//! path byte-identical to the v0.2.3 raw output. Effects are supplied per frame through
//! [`RenderEffects`] and [`ViewportRenderSession::render_frame_with_effects`].

mod d4;
pub mod effects;
pub mod lut;
pub mod presenter;
pub mod tile_cache;
pub mod tile_source;
pub mod wgpu_engine;
mod wgpu_pass;

use bytemuck::{Pod, Zeroable};
use rv_core::ImageError;

pub use effects::{OutputColorSpace, RenderEffects};
pub use lut::{ColorLut3D, MAX_LUT_3D_SIZE};
pub use presenter::{OffscreenViewportPresenter, ViewportPresenter};
pub use tile_cache::{
    DEFAULT_TILE_BUDGET_BYTES, DualPageRects, FOUR_K_DRAFT_PIXEL_THRESHOLD, LruTileCache,
    TILE_SIZE, TileCacheStats, TileKey, TileRect, ViewportRect, effective_filter, max_mip_level,
    mip_dimensions, plan_visible_tiles, select_mip_level, split_dual_page_rects, visible_tiles,
};
pub use tile_source::{
    FlatRgba16FTileSource, FlatRgbaTileSource, ProceduralTileSource, TilePixelFormat,
    TilePixelSource,
};
pub use wgpu_engine::{
    DrawSceneParams, GpuAdapterInfo, PageLayer, RenderScene, RenderedFrame, ViewportRenderSession,
    WgpuGpuContext,
};

/// GPU memory and tile sizing configuration for the renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderBudget {
    /// Edge length in pixels of a single square tile texture.
    pub tile_size_px: u32,
    /// Maximum resident GPU tile cache budget in bytes.
    pub gpu_cache_bytes: usize,
}

impl Default for RenderBudget {
    fn default() -> Self {
        Self {
            tile_size_px: TILE_SIZE,
            gpu_cache_bytes: DEFAULT_TILE_BUDGET_BYTES,
        }
    }
}

/// Minimal GPU uniform placeholder for quad rendering.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub struct ViewportUniform {
    /// Normalized viewport scale `[x, y]`.
    pub scale: [f32; 2],
    /// Normalized viewport offset `[x, y]`.
    pub offset: [f32; 2],
}

/// Returns the offscreen swap/readback texture format expected by the presenter.
#[must_use]
pub const fn offscreen_texture_format() -> wgpu::TextureFormat {
    wgpu::TextureFormat::Bgra8Unorm
}

/// Validates that requested offscreen target dimensions are non-zero.
pub fn validate_target_dimensions(width: u32, height: u32) -> Result<(), ImageError> {
    if width == 0 || height == 0 {
        return Err(ImageError::Decode(
            "render target dimensions must be non-zero".to_owned(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_tile_budget_matches_architecture_baseline() {
        let config = RenderBudget::default();
        assert_eq!(config.tile_size_px, 512);
        assert_eq!(config.gpu_cache_bytes, 256 * 1024 * 1024);
    }

    #[test]
    fn offscreen_format_and_uniform_layout_are_valid() {
        assert_eq!(offscreen_texture_format(), wgpu::TextureFormat::Bgra8Unorm);
        let uniform = ViewportUniform::zeroed();
        assert_eq!(bytemuck::bytes_of(&uniform).len(), 16);
        assert!(validate_target_dimensions(1920, 1080).is_ok());
        assert!(validate_target_dimensions(0, 1080).is_err());
    }
}
