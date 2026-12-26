// SPDX-License-Identifier: GPL-3.0-only
//! JPEG XL (`.jxl`) decoder backed by `jxl-oxide` (container and raw codestream).
//! `lcms2` is intentionally never enabled.
//!
//! Precheck working-memory budget: `jxl-oxide` VarDCT needs `fb` (3×f32 = 12 B/px) plus
//! EPF scratch (3×f32 = 12 B/px) and LF/HF metadata + RenderCache overhead, so VarDCT
//! reserves 32 B/px. Modular frames reserve 24 B/px. The precheck also adds the
//! `JxlDecoder` output buffer bytes above the 4 B/px final RGBA8 already counted by
//! `check_memory_with` (for example Rgba32F needs 12 extra B/px, Rgba16 needs 4 extra
//! B/px), so float/high-bit-depth renders cannot overshoot the 512 MiB budget while the
//! rendered image and DynamicImage output coexist. If `frame_header(0)` is unavailable,
//! the decoder fails safe by falling back to 32 B/px working memory.

use std::io::Cursor;

use image::{ColorType, ImageDecoder as _};
use jxl_oxide::frame::Encoding;
use jxl_oxide::integration::JxlDecoder;
use jxl_oxide::{AllocTracker, JxlImage};
use rv_core::{DecodedImage, FormatKind, ImageError, MAX_ICC_PROFILE_BYTES};

use super::HeaderInfo;
use super::builtin::{decode_limits_for, decode_with_decoder_and_icc};
use super::header_info_from_decoder;
use crate::DecodeLimits;

const JXL_CONTAINER_SIGNATURE: &[u8; 12] = b"\x00\x00\x00\x0CJXL \x0D\x0A\x87\x0A";
const JXL_CODESTREAM_SIGNATURE: &[u8; 2] = &[0xFF, 0x0A];

pub(crate) fn has_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(JXL_CONTAINER_SIGNATURE) || bytes.starts_with(JXL_CODESTREAM_SIGNATURE)
}

/// Conservative working-memory estimate for VarDCT frames (+ RenderCache overhead margin).
const JXL_WORKING_BYTES_PER_PIXEL: u64 = 32;
/// Conservative working-memory estimate for Modular frames (`fb` + LF/HF metadata).
const JXL_MODULAR_WORKING_BYTES_PER_PIXEL: u64 = 24;

fn output_extra_bytes_per_pixel(output_bpp: u64) -> u64 {
    output_bpp.saturating_sub(4)
}

/// Read the rendered ICC from the header image under the 4 MiB cap before any copy.
/// Embedded profiles are length-checked through `original_icc()` so an oversized
/// profile never reaches `rendered_icc()`'s `.to_vec()` clone.
fn bounded_rendered_icc(image: &JxlImage) -> Option<Vec<u8>> {
    if let Some(original) = image.original_icc()
        && original.len() > MAX_ICC_PROFILE_BYTES
    {
        log::warn!(
            "JPEG XL ICC profile exceeds {MAX_ICC_PROFILE_BYTES} bytes; falling back to sRGB"
        );
        return None;
    }
    let rendered = image.rendered_icc();
    if rendered.len() > MAX_ICC_PROFILE_BYTES {
        log::warn!(
            "JPEG XL rendered ICC profile exceeds {MAX_ICC_PROFILE_BYTES} bytes; falling back to sRGB"
        );
        return None;
    }
    Some(rendered)
}

pub(crate) fn decode(bytes: &[u8], limits: DecodeLimits) -> Result<DecodedImage, ImageError> {
    let alloc_limit = usize::try_from(limits.max_decode_alloc).unwrap_or(usize::MAX);
    let image = JxlImage::builder()
        .alloc_tracker(AllocTracker::with_limit(alloc_limit))
        .read(Cursor::new(bytes))
        .map_err(|error| {
            let message = error.to_string();
            if message.contains("failed to allocate") {
                ImageError::TooLarge(format!(
                    "JPEG XL header allocation exceeds limit: {message}"
                ))
            } else {
                ImageError::Decode(format!("JPEG XL header error: {message}"))
            }
        })?;

    let canvas_width = image.width();
    let canvas_height = image.height();
    crate::check_dimensions_with(canvas_width, canvas_height, limits)?;
    let mut effective_width = canvas_width;
    let mut effective_height = canvas_height;
    let mut working_bytes_per_pixel = JXL_WORKING_BYTES_PER_PIXEL;
    if let Some(header) = image.frame_header(0) {
        if header.have_crop {
            crate::check_dimensions_with(header.width, header.height, limits)?;
            effective_width = effective_width.max(header.width);
            effective_height = effective_height.max(header.height);
        }
        working_bytes_per_pixel = match header.encoding {
            Encoding::Modular => JXL_MODULAR_WORKING_BYTES_PER_PIXEL,
            Encoding::VarDct => JXL_WORKING_BYTES_PER_PIXEL,
        };
    }
    crate::check_dimensions_with(effective_width, effective_height, limits)?;
    let mut decoder = JxlDecoder::new(Cursor::new(bytes)).map_err(crate::map_image_error)?;
    decoder
        .set_limits(decode_limits_for(limits))
        .map_err(crate::map_image_error)?;
    let output_color_type = decoder.color_type();
    let output_bpp = u64::from(output_color_type.bytes_per_pixel());
    let final_output_bpp = if matches!(
        output_color_type,
        ColorType::L16
            | ColorType::La16
            | ColorType::Rgb16
            | ColorType::Rgba16
            | ColorType::Rgb32F
            | ColorType::Rgba32F
    ) {
        8
    } else {
        4
    };
    let estimated_working = u64::from(effective_width)
        .saturating_mul(u64::from(effective_height))
        .saturating_mul(
            working_bytes_per_pixel.saturating_add(output_extra_bytes_per_pixel(output_bpp)),
        );
    crate::check_memory_with_output(
        effective_width,
        effective_height,
        estimated_working,
        final_output_bpp,
        limits,
    )?;

    let precomputed_icc = bounded_rendered_icc(&image);
    decode_with_decoder_and_icc(decoder, FormatKind::Jxl, limits, precomputed_icc)
}

pub(crate) fn probe_header(bytes: &[u8]) -> HeaderInfo {
    match JxlDecoder::new(Cursor::new(bytes)) {
        Ok(decoder) => header_info_from_decoder(&decoder),
        Err(_) => HeaderInfo::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::output_extra_bytes_per_pixel;

    #[test]
    fn output_extra_bytes_counts_float_and_high_bit_depth_buffers() {
        assert_eq!(output_extra_bytes_per_pixel(1), 0);
        assert_eq!(output_extra_bytes_per_pixel(3), 0);
        assert_eq!(output_extra_bytes_per_pixel(4), 0);
        assert_eq!(output_extra_bytes_per_pixel(8), 4);
        assert_eq!(output_extra_bytes_per_pixel(16), 12);
    }
}
