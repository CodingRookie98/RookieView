// SPDX-License-Identifier: GPL-3.0-only
//! JPEG XL (`.jxl`) decoder backed by `jxl-oxide` (container and raw codestream).
//! `lcms2` is intentionally never enabled.

use std::io::Cursor;

use image::ImageDecoder as _;
use jxl_oxide::integration::JxlDecoder;
use rv_core::{DecodedImage, FormatKind, ImageError};

use super::HeaderInfo;
use super::builtin::{decode_limits_for, decode_with_decoder};
use super::header_info_from_decoder;
use crate::DecodeLimits;

const JXL_CONTAINER_SIGNATURE: &[u8; 12] = b"\x00\x00\x00\x0CJXL \x0D\x0A\x87\x0A";
const JXL_CODESTREAM_SIGNATURE: &[u8; 2] = &[0xFF, 0x0A];

pub(crate) fn has_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(JXL_CONTAINER_SIGNATURE) || bytes.starts_with(JXL_CODESTREAM_SIGNATURE)
}

/// Estimated peak working memory per pixel for `jxl-oxide`'s default VarDCT + EPF pipeline
/// (`fb`: 3×f32 = 12 B/px, `EPF scratch`: 3×f32 = 12 B/px).
const JXL_WORKING_BYTES_PER_PIXEL: u64 = 24;

pub(crate) fn decode(bytes: &[u8], limits: DecodeLimits) -> Result<DecodedImage, ImageError> {
    let mut decoder = JxlDecoder::new(Cursor::new(bytes)).map_err(crate::map_image_error)?;
    let (width, height) = decoder.dimensions();
    crate::check_dimensions_with(width, height, limits)?;
    let estimated_working = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(JXL_WORKING_BYTES_PER_PIXEL);
    crate::check_memory_with(width, height, estimated_working, limits)?;
    decoder
        .set_limits(decode_limits_for(limits))
        .map_err(crate::map_image_error)?;
    decode_with_decoder(decoder, FormatKind::Jxl, limits)
}

pub(crate) fn probe_header(bytes: &[u8]) -> HeaderInfo {
    match JxlDecoder::new(Cursor::new(bytes)) {
        Ok(decoder) => header_info_from_decoder(&decoder),
        Err(_) => HeaderInfo::default(),
    }
}
