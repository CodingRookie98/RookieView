// SPDX-License-Identifier: GPL-3.0-only
//! OpenEXR (.exr) decoder preserving scene-linear float pixels as RGBA16F.
//!
//! image's OpenEXR adapter selects the first non-deep RGB/RGBA header and returns an error
//! for deep-only or non-RGB files, which matches ADR-0010 section 2.2 (A2).

use std::io::Cursor;

use image::{DynamicImage, ImageDecoder as _, ImageFormat, ImageReader};
use rv_core::{ColorInfo, ColorPrimaries, DecodedImage, FormatKind, ImageError, TransferFunction};

use super::HeaderInfo;
use super::builtin::{decode_limits_for, image_probe_header};
use crate::DecodeLimits;
use crate::color::{f32_to_f16, linear_color_info};

/// OpenEXR version-field bit 11 marks deep-data files (not supported by image's exr
/// adapter, whose header model never sets deep).
const EXR_DEEP_DATA_FLAG: u32 = 1 << 11;

fn has_deep_data_flag(bytes: &[u8]) -> bool {
    bytes
        .get(4..8)
        .and_then(|raw| <[u8; 4]>::try_from(raw).ok())
        .map(u32::from_le_bytes)
        .is_some_and(|flags| flags & EXR_DEEP_DATA_FLAG != 0)
}

fn sanitize_exr(value: f32) -> f32 {
    if value.is_nan() {
        0.0
    } else if value.is_infinite() {
        if value.is_sign_positive() {
            65_504.0
        } else {
            0.0
        }
    } else {
        value.clamp(0.0, 65_504.0)
    }
}

fn sanitize_alpha(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else if value > 0.0 {
        1.0
    } else {
        0.0
    }
}

pub(crate) fn decode(bytes: &[u8], limits: DecodeLimits) -> Result<DecodedImage, ImageError> {
    if has_deep_data_flag(bytes) {
        return Err(ImageError::Unsupported(
            "deep OpenEXR data is not supported".into(),
        ));
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::OpenExr);
    reader.limits(decode_limits_for(limits));
    let decoder = reader.into_decoder().map_err(crate::map_image_error)?;
    let (width, height) = decoder.dimensions();
    crate::check_dimensions_with(width, height, limits)?;
    // Charge native EXR bytes + RGBA32F conversion buffer (16 B/px) + RGBA16F output (8 B/px).
    crate::check_memory_with_float_conversion(width, height, decoder.total_bytes(), 16, limits)?;

    let image = DynamicImage::from_decoder(decoder).map_err(crate::map_image_error)?;
    if image.width() != width || image.height() != height {
        return Err(ImageError::Decode(format!(
            "EXR decoder reported {width}x{height} but produced {}x{}",
            image.width(),
            image.height()
        )));
    }
    let rgba32 = image.to_rgba32f();
    let pixel_count = usize::try_from(u64::from(width) * u64::from(height))
        .map_err(|_| ImageError::TooLarge("EXR output does not fit in memory".into()))?;
    if rgba32.as_raw().len() != pixel_count.saturating_mul(4) {
        return Err(ImageError::Decode(
            "EXR decoder produced an unexpected float RGBA buffer length".into(),
        ));
    }
    let mut words: Vec<u16> = Vec::new();
    words
        .try_reserve_exact(pixel_count.saturating_mul(4))
        .map_err(|_| ImageError::TooLarge("cannot allocate EXR RGBA16F output buffer".into()))?;
    for pixel in rgba32.pixels() {
        words.push(f32_to_f16(sanitize_exr(pixel[0])));
        words.push(f32_to_f16(sanitize_exr(pixel[1])));
        words.push(f32_to_f16(sanitize_exr(pixel[2])));
        words.push(f32_to_f16(sanitize_alpha(pixel[3])));
    }
    let color = linear_color_info(
        ColorInfo {
            primaries: ColorPrimaries::Bt709,
            transfer: TransferFunction::Linear,
            is_hdr: true,
            ..ColorInfo::srgb()
        },
        true,
    );
    Ok(DecodedImage::from_rgba16f(width, height, words, FormatKind::Exr).with_color(color))
}

pub(crate) fn probe_header(bytes: &[u8]) -> HeaderInfo {
    if has_deep_data_flag(bytes) {
        return HeaderInfo::default();
    }
    image_probe_header(bytes, ImageFormat::OpenExr)
}
