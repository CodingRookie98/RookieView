// SPDX-License-Identifier: GPL-3.0-only
//! Radiance HDR (.hdr) decoder preserving scene-linear radiance as RGBA16F.
//!
//! v0.3.0 removes the old 8-bit soft-shoulder SDR preview: tone mapping now belongs to
//! the GPU linear pipeline, so decode keeps linear highlights for BT.2408/Reinhard/Clip.

use std::io::Cursor;

use image::{DynamicImage, ImageDecoder as _, ImageFormat, ImageReader};
use rv_core::{ColorInfo, ColorPrimaries, DecodedImage, FormatKind, ImageError, TransferFunction};

use super::HeaderInfo;
use super::builtin::{decode_limits_for, image_probe_header};
use crate::DecodeLimits;
use crate::color::{f32_to_f16, linear_color_info};

fn map_hdr_error(error: image::ImageError) -> ImageError {
    match error {
        image::ImageError::Limits(limit) => ImageError::TooLarge(limit.to_string()),
        other => ImageError::Decode(format!("HDR decode error: {other}")),
    }
}

fn sanitize_radiance(value: f32) -> f32 {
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

pub(crate) fn decode(bytes: &[u8], limits: DecodeLimits) -> Result<DecodedImage, ImageError> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Hdr);
    reader.limits(decode_limits_for(limits));
    let decoder = reader.into_decoder().map_err(map_hdr_error)?;
    let (width, height) = decoder.dimensions();
    crate::check_dimensions_with(width, height, limits)?;
    // Charge native HDR bytes + RGB32F conversion buffer (12 B/px) + RGBA16F output (8 B/px).
    crate::check_memory_with_float_conversion(width, height, decoder.total_bytes(), 12, limits)?;

    let image = DynamicImage::from_decoder(decoder).map_err(map_hdr_error)?;
    if image.width() != width || image.height() != height {
        return Err(ImageError::Decode(format!(
            "HDR decoder reported {width}x{height} but produced {}x{}",
            image.width(),
            image.height()
        )));
    }

    let rgb32 = image.to_rgb32f();
    let pixel_count = usize::try_from(u64::from(width) * u64::from(height))
        .map_err(|_| ImageError::TooLarge("HDR output does not fit in memory".into()))?;
    if rgb32.as_raw().len() != pixel_count.saturating_mul(3) {
        return Err(ImageError::Decode(
            "HDR decoder produced an unexpected float buffer length".into(),
        ));
    }
    let mut words: Vec<u16> = Vec::new();
    words
        .try_reserve_exact(pixel_count.saturating_mul(4))
        .map_err(|_| ImageError::TooLarge("cannot allocate HDR RGBA16F output buffer".into()))?;
    for pixel in rgb32.pixels() {
        words.push(f32_to_f16(sanitize_radiance(pixel[0])));
        words.push(f32_to_f16(sanitize_radiance(pixel[1])));
        words.push(f32_to_f16(sanitize_radiance(pixel[2])));
        words.push(f32_to_f16(1.0));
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
    Ok(DecodedImage::from_rgba16f(width, height, words, FormatKind::Hdr).with_color(color))
}

pub(crate) fn probe_header(bytes: &[u8]) -> HeaderInfo {
    image_probe_header(bytes, ImageFormat::Hdr)
}
