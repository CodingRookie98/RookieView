// SPDX-License-Identifier: GPL-3.0-only
//! Radiance HDR (`.hdr`) decoder with SDR preview tone mapping.
//!
//! True HDR10/PQ output is deferred to v0.3.0; this path maps linear RGBE radiance with a
//! soft highlight shoulder so standard SDR content renders faithfully without clipping.

use std::io::Cursor;

use image::{DynamicImage, ImageDecoder as _, ImageFormat, ImageReader};
use rv_core::{DecodedImage, FormatKind, ImageError};

use super::HeaderInfo;
use super::builtin::image_probe_header;

/// Soft shoulder start: values at or below this are passed through unchanged.
const TONE_SHOULDER: f32 = 0.75;

fn tone_map_sdr(value: f32) -> u8 {
    if value.is_nan() {
        return 0;
    }
    let linear = value.max(0.0);
    let mapped = if linear <= TONE_SHOULDER {
        linear
    } else if linear.is_infinite() {
        1.0
    } else {
        TONE_SHOULDER
            + (1.0 - TONE_SHOULDER)
                * (1.0 - (-(linear - TONE_SHOULDER) / (1.0 - TONE_SHOULDER)).exp())
    };
    (mapped.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn map_hdr_error(error: image::ImageError) -> ImageError {
    match error {
        image::ImageError::Limits(limit) => ImageError::TooLarge(limit.to_string()),
        // Malformed/truncated HDR headers can surface as `Unsupported` from the image
        // crate (e.g. a truncated FORMAT line); report them as Decode at this boundary.
        other => ImageError::Decode(format!("HDR decode error: {other}")),
    }
}

pub(crate) fn decode(bytes: &[u8]) -> Result<DecodedImage, ImageError> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(crate::MAX_DIMENSION);
    limits.max_image_height = Some(crate::MAX_DIMENSION);
    limits.max_alloc = Some(crate::MAX_DECODE_ALLOC);

    let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Hdr);
    reader.limits(limits);
    let decoder = reader.into_decoder().map_err(map_hdr_error)?;
    let (width, height) = decoder.dimensions();
    crate::check_dimensions(width, height)?;
    crate::check_memory(width, height, decoder.total_bytes())?;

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
    if rgb32.as_raw().len() != pixel_count * 3 {
        return Err(ImageError::Decode(
            "HDR decoder produced an unexpected float buffer length".into(),
        ));
    }

    let mut rgba8 = Vec::with_capacity(pixel_count * 4);
    for pixel in rgb32.pixels() {
        rgba8.push(tone_map_sdr(pixel[0]));
        rgba8.push(tone_map_sdr(pixel[1]));
        rgba8.push(tone_map_sdr(pixel[2]));
        rgba8.push(255);
    }

    Ok(DecodedImage {
        width,
        height,
        rgba8,
        format: FormatKind::Hdr,
    })
}

pub(crate) fn probe_header(bytes: &[u8]) -> HeaderInfo {
    image_probe_header(bytes, ImageFormat::Hdr)
}
