// SPDX-License-Identifier: GPL-3.0-only

//! Tile pixel source trait and CPU/procedural helpers for on-demand GPU upload.
//!
//! Sources declare either Rgba8Unorm (sRGB-encoded 4 B/px) or Rgba16Float (linear-light
//! 8 B/px) pixels. Legacy implementors keep compiling because every new trait method has a
//! default: Rgba8Unorm + sRGB ColorInfo and an sRGB-to-linear RGBA16F conversion fallback.

use rv_core::{ColorInfo, half_to_f32};

use crate::tile_cache::TileRect;

/// Pixel storage format uploaded for a tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TilePixelFormat {
    /// sRGB-encoded RGBA8 texture (4 bytes per pixel).
    #[default]
    Rgba8Unorm,
    /// Linear-light RGBA half-float texture (8 bytes per pixel).
    Rgba16Float,
}

impl TilePixelFormat {
    /// Exact decoded bytes per pixel for this tile format.
    #[must_use]
    pub const fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Rgba8Unorm => 4,
            Self::Rgba16Float => 8,
        }
    }
}

/// Source tile pixel provider callback interface for on-demand tile upload.
pub trait TilePixelSource {
    /// Fill RGBA8 pixels for `rect` at `rect.key.level` into `dst` (`width * height * 4` bytes).
    fn read_tile_rgba8(&self, rect: TileRect, dst: &mut Vec<u8>);

    /// Storage format this source uploads. Legacy sources remain Rgba8Unorm.
    fn pixel_format(&self) -> TilePixelFormat {
        TilePixelFormat::Rgba8Unorm
    }

    /// Fill linear-light RGBA16F words for `rect` (`width * height * 4` u16 words).
    ///
    /// The default converts `read_tile_rgba8` through the exact sRGB EOTF, allowing any
    /// existing source to render through the linear pipeline without a new implementation.
    fn read_tile_rgba16f(&self, rect: TileRect, dst: &mut Vec<u16>) {
        let mut rgba8 = Vec::new();
        self.read_tile_rgba8(rect, &mut rgba8);
        dst.clear();
        let expected_words = (rect.width as usize)
            .saturating_mul(rect.height as usize)
            .saturating_mul(4);
        dst.reserve(expected_words);
        for pixel in rgba8.as_chunks::<4>().0 {
            dst.push(f32_to_f16(srgb_to_linear(f32::from(pixel[0]) / 255.0)));
            dst.push(f32_to_f16(srgb_to_linear(f32::from(pixel[1]) / 255.0)));
            dst.push(f32_to_f16(srgb_to_linear(f32::from(pixel[2]) / 255.0)));
            dst.push(f32_to_f16(f32::from(pixel[3]) / 255.0));
        }
        if dst.len() < expected_words {
            dst.resize(expected_words, 0);
        } else {
            dst.truncate(expected_words);
        }
    }

    /// Color interpretation of this source; used for HDR tone-mapping selection.
    fn color_info(&self) -> ColorInfo {
        ColorInfo::srgb()
    }

    /// Optional 3x3 row-major linear-light source-to-Rec.709 gamut conversion matrix.
    ///
    /// When `Some`, overrides [`crate::RenderEffects::gamut_matrix`] for this page so dual-page
    /// views can display heterogeneous wide-gamut `Rgba16Float` images without CPU copies.
    fn gamut_matrix(&self) -> Option<[[f32; 3]; 3]> {
        None
    }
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

/// Flat linear-light RGBA16F image source (EXR/HDR/high-bit decoders, tests).
pub struct FlatRgba16FTileSource {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Tightly packed RGBA16F words (four IEEE 754 binary16 words per pixel).
    pub rgba16f: Vec<u16>,
    /// Source color interpretation (is_hdr selects HDR tone mapping).
    pub color: ColorInfo,
}

impl FlatRgba16FTileSource {
    /// Wrap already-encoded RGBA16F words with explicit color metadata.
    #[must_use]
    pub fn new(width: u32, height: u32, rgba16f: Vec<u16>, color: ColorInfo) -> Self {
        Self {
            width,
            height,
            rgba16f,
            color,
        }
    }

    /// Build a source from linear-light RGBA f32 pixels (one `[r,g,b,a]` per pixel).
    #[must_use]
    pub fn from_f32_pixels(width: u32, height: u32, pixels: &[[f32; 4]], color: ColorInfo) -> Self {
        let mut rgba16f = Vec::with_capacity(pixels.len().saturating_mul(4));
        for pixel in pixels {
            rgba16f.push(f32_to_f16(pixel[0]));
            rgba16f.push(f32_to_f16(pixel[1]));
            rgba16f.push(f32_to_f16(pixel[2]));
            rgba16f.push(f32_to_f16(pixel[3]));
        }
        Self::new(width, height, rgba16f, color)
    }
}

impl TilePixelSource for FlatRgba16FTileSource {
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
                if let Some(pixel) = self.rgba16f.get(idx..idx + 4) {
                    dst.extend_from_slice(&[
                        linear_to_srgb_u8(pixel[0]),
                        linear_to_srgb_u8(pixel[1]),
                        linear_to_srgb_u8(pixel[2]),
                        linear_to_unorm_u8(pixel[3]),
                    ]);
                } else {
                    dst.extend_from_slice(&[0, 0, 0, 0]);
                }
            }
        }
    }

    fn pixel_format(&self) -> TilePixelFormat {
        TilePixelFormat::Rgba16Float
    }

    fn read_tile_rgba16f(&self, rect: TileRect, dst: &mut Vec<u16>) {
        let step = 1u32 << rect.key.level.min(10);
        dst.clear();
        dst.reserve(rect.width as usize * rect.height as usize * 4);
        for ty in 0..rect.height {
            let sy = ((rect.y + ty) * step).min(self.height.saturating_sub(1));
            let row_base = (sy as usize) * (self.width as usize) * 4;
            for tx in 0..rect.width {
                let sx = ((rect.x + tx) * step).min(self.width.saturating_sub(1));
                let idx = row_base + (sx as usize) * 4;
                if let Some(pixel) = self.rgba16f.get(idx..idx + 4) {
                    dst.extend_from_slice(pixel);
                } else {
                    dst.extend_from_slice(&[0, 0, 0, 0]);
                }
            }
        }
    }

    fn color_info(&self) -> ColorInfo {
        self.color.clone()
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

fn srgb_to_linear(encoded: f32) -> f32 {
    let x = if encoded.is_finite() {
        encoded.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(linear: f32) -> f32 {
    let x = if linear.is_finite() {
        linear.clamp(0.0, 1.0)
    } else if linear > 0.0 {
        1.0
    } else {
        0.0
    };
    if x <= 0.003_130_8 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

fn linear_to_srgb_u8(bits: u16) -> u8 {
    let encoded = linear_to_srgb(half_to_f32(bits));
    (encoded.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn linear_to_unorm_u8(bits: u16) -> u8 {
    let value = half_to_f32(bits);
    let clamped = if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else if value > 0.0 {
        1.0
    } else {
        0.0
    };
    (clamped * 255.0).round() as u8
}

/// Convert a linear f32 to IEEE 754 binary16 (round-to-nearest-even).
pub(crate) fn f32_to_f16(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32;
    let mantissa = bits & 0x007f_ffff;
    if exponent == 0xff {
        return if mantissa == 0 {
            sign | 0x7c00
        } else {
            sign | 0x7e00
        };
    }
    if exponent == 0 {
        return sign;
    }
    let half_exp = exponent - 127 + 15;
    if half_exp >= 31 {
        return sign | 0x7c00;
    }
    if half_exp <= 0 {
        if half_exp < -10 {
            return sign;
        }
        let shift = (14 - half_exp) as u32;
        let rounded = round_shift(mantissa | 0x0080_0000, shift);
        return sign | (rounded as u16 & 0x7fff);
    }
    let half_mant = mantissa >> 13;
    let remainder = mantissa & 0x1fff;
    let mut rounded = half_mant;
    if remainder > 0x1000 || (remainder == 0x1000 && half_mant & 1 == 1) {
        rounded += 1;
    }
    let mut final_exp = half_exp;
    if rounded == 0x400 {
        final_exp += 1;
        rounded = 0;
    }
    if final_exp >= 31 {
        return sign | 0x7c00;
    }
    sign | ((final_exp as u16) << 10) | (rounded as u16)
}

fn round_shift(value: u32, shift: u32) -> u32 {
    if shift == 0 {
        return value;
    }
    if shift >= 32 {
        return 0;
    }
    let half = 1u32 << (shift - 1);
    let remainder = value & ((1u32 << shift) - 1);
    let base = value >> shift;
    if remainder > half || (remainder == half && base & 1 == 1) {
        base + 1
    } else {
        base
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile_cache::TileKey;

    fn rect(width: u32, height: u32) -> TileRect {
        TileRect {
            key: TileKey {
                image_id: 1,
                level: 0,
                col: 0,
                row: 0,
            },
            x: 0,
            y: 0,
            width,
            height,
        }
    }

    #[test]
    fn tile_pixel_format_byte_widths_are_four_and_eight() {
        assert_eq!(TilePixelFormat::default(), TilePixelFormat::Rgba8Unorm);
        assert_eq!(TilePixelFormat::Rgba8Unorm.bytes_per_pixel(), 4);
        assert_eq!(TilePixelFormat::Rgba16Float.bytes_per_pixel(), 8);
    }

    #[test]
    fn legacy_source_defaults_to_rgba8_and_converts_to_linear_half_through_srgb_eotf() {
        let source = FlatRgbaTileSource {
            width: 2,
            height: 1,
            rgba8: vec![255, 0, 128, 128, 0, 255, 0, 255],
        };
        assert_eq!(source.pixel_format(), TilePixelFormat::Rgba8Unorm);
        assert_eq!(source.color_info(), ColorInfo::srgb());
        let mut words = Vec::new();
        source.read_tile_rgba16f(rect(2, 1), &mut words);
        assert_eq!(words.len(), 8);
        assert_eq!(words[0], 0x3c00, "sRGB white -> linear 1.0");
        assert_eq!(words[1], 0);
        assert!((half_to_f32(words[2]) - 0.215_86).abs() < 0.002);
        assert!(
            (half_to_f32(words[3]) - 0.501_96).abs() < 0.002,
            "alpha is linear normalized"
        );
        assert_eq!(words[4], 0);
        assert_eq!(words[5], 0x3c00);
    }

    #[test]
    fn flat_rgba16f_source_declares_float_format_and_preserves_hdr_words() {
        let color = ColorInfo {
            is_hdr: true,
            ..ColorInfo::srgb()
        };
        let source = FlatRgba16FTileSource::from_f32_pixels(
            2,
            1,
            &[[2.5, 0.25, 0.5, 1.0], [4.0, 0.0, 0.75, 0.5]],
            color.clone(),
        );
        assert_eq!(source.pixel_format(), TilePixelFormat::Rgba16Float);
        assert_eq!(source.color_info(), color);
        let mut words = Vec::new();
        source.read_tile_rgba16f(rect(2, 1), &mut words);
        assert_eq!(words.len(), 8);
        assert!((half_to_f32(words[0]) - 2.5).abs() < 0.01);
        assert!((half_to_f32(words[4]) - 4.0).abs() < 0.02);
        assert_eq!(words[3], 0x3c00);
        let mut sdr = Vec::new();
        source.read_tile_rgba8(rect(2, 1), &mut sdr);
        assert_eq!(sdr.len(), 8);
        assert_eq!(sdr[0], 255, "HDR 2.5 clamps to white in SDR preview");
        assert!((i32::from(sdr[1]) - 137).abs() <= 1);
    }
}
