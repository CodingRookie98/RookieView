// SPDX-License-Identifier: GPL-3.0-only
//! OpenEXR (`.exr`) decoder.
//!
//! `image`'s OpenEXR adapter selects the first non-deep RGB/RGBA header and returns an
//! error for deep-only or non-RGB files, which matches `ADR-0010 §2.2 (A2)`.

use image::ImageFormat;
use rv_core::{DecodedImage, FormatKind, ImageError};

use super::HeaderInfo;
use super::builtin::{decode_with_image_format, image_probe_header};
use crate::DecodeLimits;

/// OpenEXR version-field bit 11 marks deep-data files (not supported by `image`'s exr
/// adapter, whose header model never sets `deep`).
const EXR_DEEP_DATA_FLAG: u32 = 1 << 11;

fn has_deep_data_flag(bytes: &[u8]) -> bool {
    bytes
        .get(4..8)
        .and_then(|raw| <[u8; 4]>::try_from(raw).ok())
        .map(u32::from_le_bytes)
        .is_some_and(|flags| flags & EXR_DEEP_DATA_FLAG != 0)
}

pub(crate) fn decode(bytes: &[u8], limits: DecodeLimits) -> Result<DecodedImage, ImageError> {
    if has_deep_data_flag(bytes) {
        return Err(ImageError::Unsupported(
            "deep OpenEXR data is not supported".into(),
        ));
    }
    decode_with_image_format(bytes, FormatKind::Exr, ImageFormat::OpenExr, limits)
}

pub(crate) fn probe_header(bytes: &[u8]) -> HeaderInfo {
    if has_deep_data_flag(bytes) {
        return HeaderInfo::default();
    }
    image_probe_header(bytes, ImageFormat::OpenExr)
}
