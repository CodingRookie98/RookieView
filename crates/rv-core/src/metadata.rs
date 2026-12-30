// SPDX-License-Identifier: GPL-3.0-only
//! Image EXIF/file metadata and streaming animation frame DTOs.

use std::sync::Arc;

use crate::FormatKind;
use crate::color::GainMapInfo;

/// Structured file and EXIF metadata extracted independently of pixel decoding.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ImageMetadata {
    pub file_name: String,
    pub file_size_bytes: u64,
    pub modified_unix_secs: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub format: Option<FormatKind>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub software: Option<String>,
    pub taken_at: Option<String>,
    pub exposure_time: Option<String>,
    pub f_number: Option<String>,
    pub iso: Option<u32>,
    pub focal_length: Option<String>,
    pub gps_lat_lon: Option<(f64, f64)>,
    /// Artist or photographer (EXIF `Artist`).
    pub artist: Option<String>,
    /// Copyright notice (EXIF `Copyright`).
    pub copyright: Option<String>,
    /// Lens model (EXIF `LensModel`).
    pub lens_model: Option<String>,
    /// Exposure program description (EXIF `ExposureProgram`).
    pub exposure_program: Option<String>,
    /// Metering mode description (EXIF `MeteringMode`).
    pub metering_mode: Option<String>,
    /// Flash status description (EXIF `Flash`).
    pub flash: Option<String>,
    /// White-balance description (EXIF `WhiteBalance`).
    pub white_balance: Option<String>,
    /// Color space description (EXIF `ColorSpace` or embedded ICC profile).
    pub color_space: Option<String>,
    /// Bits per sample or channel when reported by the decoder.
    pub bit_depth: Option<u32>,
    /// Pixel layout description (for example `RGB`, `RGBA`, or `Gray`).
    pub pixel_format: Option<String>,
    /// Raw EXIF orientation tag (`1`–`8`) before upright normalization.
    pub orientation: Option<u32>,
    /// Read-only HDR Gain Map metadata summary (Ultra HDR XMP / ISO 21496-1), if detected.
    pub gain_map: Option<GainMapInfo>,
}

/// Single composited RGBA8 frame yielded by an [`crate::AnimatedImageStream`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimationFrame {
    pub index: usize,
    pub width: u32,
    pub height: u32,
    pub rgba8: Arc<[u8]>,
    pub delay_ms: u32,
}
