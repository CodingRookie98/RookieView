// SPDX-License-Identifier: GPL-3.0-only
//! Image EXIF/file metadata and streaming animation frame DTOs.

use std::sync::Arc;

use crate::FormatKind;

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
