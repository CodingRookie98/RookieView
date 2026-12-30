// SPDX-License-Identifier: GPL-3.0-only

//! Platform-independent 3D color lookup table descriptor and GPU upload helper.
//!
//! Callers (e.g. `rv-app`) bake ICC transforms into `Rgba16Float` lattice data via `moxcms`
//! and pass the resulting [`ColorLut3D`] into [`crate::ViewportRenderSession::set_monitor_lut_3d`].
//! `rv-render` remains free of CMS/platform dependencies.

use std::sync::Arc;

use rv_core::ImageError;

use crate::tile_source::f32_to_f16;

/// Maximum edge length permitted for a 3D color LUT texture (`N x N x N`).
pub const MAX_LUT_3D_SIZE: u32 = 128;

/// Platform-independent 3D color LUT stored as linear/encoded `Rgba16Float` words.
///
/// Voxels are tightly packed in `(r, g, b)` order with `r` fastest, `g` middle, and `b` slowest:
/// `voxel_index = ((b * size + g) * size + r) * 4`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorLut3D {
    /// Opaque cache identifier supplied by the caller; matching `(id, size)` skips re-upload.
    pub id: u64,
    /// Lattice edge length `N` (`1..=MAX_LUT_3D_SIZE`, typically `33`).
    pub size: u32,
    /// Tightly packed IEEE 754 binary16 RGBA words (`size^3 * 4` elements).
    pub rgba16f: Arc<[u16]>,
}

impl ColorLut3D {
    /// Validate and construct a [`ColorLut3D`] descriptor.
    ///
    /// # Errors
    ///
    /// Returns [`ImageError::Decode`] when `size` is zero, exceeds [`MAX_LUT_3D_SIZE`],
    /// or `rgba16f.len()` does not equal `size^3 * 4`.
    pub fn new(id: u64, size: u32, rgba16f: Arc<[u16]>) -> Result<Self, ImageError> {
        let expected_words = expected_lut_words(size)?;
        if rgba16f.len() != expected_words {
            return Err(ImageError::Decode(format!(
                "invalid 3D LUT length for size {size}: expected {expected_words} u16 words, got {}",
                rgba16f.len()
            )));
        }
        Ok(Self { id, size, rgba16f })
    }

    /// Build an identity `size^3` 3D LUT (`id = 0`).
    ///
    /// # Errors
    ///
    /// Returns [`ImageError::Decode`] when `size` is zero or exceeds [`MAX_LUT_3D_SIZE`].
    pub fn identity(size: u32) -> Result<Self, ImageError> {
        let expected_words = expected_lut_words(size)?;
        let mut words = Vec::with_capacity(expected_words);
        let denom = (size.saturating_sub(1)).max(1) as f32;
        let one = f32_to_f16(1.0);
        for b in 0..size {
            let bf = if size == 1 { 0.0 } else { b as f32 / denom };
            let bh = f32_to_f16(bf);
            for g in 0..size {
                let gf = if size == 1 { 0.0 } else { g as f32 / denom };
                let gh = f32_to_f16(gf);
                for r in 0..size {
                    let rf = if size == 1 { 0.0 } else { r as f32 / denom };
                    words.push(f32_to_f16(rf));
                    words.push(gh);
                    words.push(bh);
                    words.push(one);
                }
            }
        }
        Ok(Self {
            id: 0,
            size,
            rgba16f: Arc::from(words),
        })
    }

    /// Cache identifier of this LUT.
    #[must_use]
    pub const fn id(&self) -> u64 {
        self.id
    }

    /// Edge length `N` of the `N x N x N` lattice.
    #[must_use]
    pub const fn size(&self) -> u32 {
        self.size
    }

    /// Exact byte size of the `Rgba16Float` payload (`size^3 * 4 * 2`).
    #[must_use]
    pub fn byte_len(&self) -> usize {
        self.rgba16f
            .len()
            .saturating_mul(std::mem::size_of::<u16>())
    }
}

fn expected_lut_words(size: u32) -> Result<usize, ImageError> {
    if size == 0 || size > MAX_LUT_3D_SIZE {
        return Err(ImageError::Decode(format!(
            "invalid 3D LUT size {size}: must be in 1..={MAX_LUT_3D_SIZE}"
        )));
    }
    let side = size as usize;
    side.checked_mul(side)
        .and_then(|v| v.checked_mul(side))
        .and_then(|v| v.checked_mul(4))
        .ok_or_else(|| ImageError::TooLarge(format!("3D LUT size overflow for {size}")))
}

pub(crate) struct GpuLut3D {
    _texture: wgpu::Texture,
    pub(crate) view: wgpu::TextureView,
    pub(crate) id: u64,
    pub(crate) size: u32,
}

impl GpuLut3D {
    pub(crate) fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        max_dim_3d: u32,
        lut: &ColorLut3D,
    ) -> Result<Self, ImageError> {
        let expected_words = expected_lut_words(lut.size)?;
        if lut.rgba16f.len() != expected_words {
            return Err(ImageError::Decode(format!(
                "invalid 3D LUT length for size {}: expected {expected_words} u16 words, got {}",
                lut.size,
                lut.rgba16f.len()
            )));
        }
        if lut.size > max_dim_3d {
            return Err(ImageError::TooLarge(format!(
                "3D LUT size {} exceeds device max_texture_dimension_3d ({max_dim_3d})",
                lut.size
            )));
        }
        Ok(upload_unchecked(
            device,
            queue,
            lut.id,
            lut.size,
            &lut.rgba16f,
        ))
    }

    pub(crate) fn upload_identity_default(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let zero = f32_to_f16(0.0);
        let one = f32_to_f16(1.0);
        // 2x2x2 identity cube (r fastest, g middle, b slowest): 8 voxels * 4 u16 = 64 bytes.
        let words: [u16; 32] = [
            zero, zero, zero, one, one, zero, zero, one, zero, one, zero, one, one, one, zero, one,
            zero, zero, one, one, one, zero, one, one, zero, one, one, one, one, one, one, one,
        ];
        upload_unchecked(device, queue, 0, 2, &words)
    }
}

fn upload_unchecked(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    id: u64,
    size: u32,
    rgba16f: &[u16],
) -> GpuLut3D {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("rv-monitor-lut-3d"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: size,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let bytes: &[u8] = bytemuck::cast_slice(rgba16f);
    let bytes_per_row = size.saturating_mul(8);
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(bytes_per_row),
            rows_per_image: Some(size),
        },
        wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: size,
        },
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        label: Some("rv-monitor-lut-3d-view"),
        dimension: Some(wgpu::TextureViewDimension::D3),
        ..Default::default()
    });
    GpuLut3D {
        _texture: texture,
        view,
        id,
        size,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_lut_3d_validates_bounds_and_builds_identity_lattice() {
        assert!(ColorLut3D::identity(0).is_err());
        assert!(ColorLut3D::identity(MAX_LUT_3D_SIZE + 1).is_err());
        assert!(ColorLut3D::new(7, 2, Arc::from(vec![0u16; 31])).is_err());

        let lut = ColorLut3D::identity(2).expect("2x2x2 identity LUT");
        assert_eq!(lut.id(), 0);
        assert_eq!(lut.size(), 2);
        assert_eq!(lut.byte_len(), 64);
        assert_eq!(lut.rgba16f.len(), 32);
        let one = f32_to_f16(1.0);
        // Voxel (r=1, g=0, b=0) is index 1 * 4 = 4.
        assert_eq!(&lut.rgba16f[4..8], &[one, 0, 0, one]);
        // Voxel (r=0, g=1, b=1) is index ((1*2 + 1)*2 + 0)*4 = 24.
        assert_eq!(&lut.rgba16f[24..28], &[0, one, one, one]);
    }
}
