// SPDX-License-Identifier: GPL-3.0-only
//! JPEG 2000 (`.jp2` container / `.j2k` / `.j2c` raw codestream) decoder backed by
//! `hayro-jpeg2000` (pure Rust, `std` feature only; no `simd`, no `image` feature).

use hayro_jpeg2000::{ColorSpace, DecodeSettings, DecoderContext, Image};
use rv_core::{DecodedImage, FormatKind, ImageError};

use super::HeaderInfo;
use crate::DecodeLimits;

const JP2_SIGNATURE: &[u8; 12] = b"\x00\x00\x00\x0CjP  \x0D\x0A\x87\x0A";
const J2K_CODESTREAM_SIGNATURE: &[u8; 4] = b"\xFF\x4F\xFF\x51";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Jp2ColorKind {
    Gray,
    Rgb,
    Cmyk,
    Other,
}

fn color_kind(color_space: &ColorSpace) -> Jp2ColorKind {
    match color_space {
        ColorSpace::Gray => Jp2ColorKind::Gray,
        ColorSpace::RGB => Jp2ColorKind::Rgb,
        ColorSpace::CMYK => Jp2ColorKind::Cmyk,
        ColorSpace::Unknown { .. } | ColorSpace::Icc { .. } => Jp2ColorKind::Other,
    }
}

pub(crate) fn has_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(JP2_SIGNATURE) || bytes.starts_with(J2K_CODESTREAM_SIGNATURE)
}

fn decode_error(context: &str, error: impl std::fmt::Display) -> ImageError {
    ImageError::Decode(format!("JPEG 2000 {context}: {error}"))
}

pub(crate) fn decode(bytes: &[u8], limits: DecodeLimits) -> Result<DecodedImage, ImageError> {
    let settings = DecodeSettings::default();
    let image =
        Image::new(bytes, &settings).map_err(|error| decode_error("header error", error))?;
    let (width, height) = (image.width(), image.height());
    crate::check_dimensions_with(width, height, limits)?;

    let color = color_kind(image.color_space());
    if color == Jp2ColorKind::Other {
        return Err(ImageError::Unsupported(format!(
            "unsupported JPEG 2000 color space: {:?}",
            image.color_space()
        )));
    }
    let has_alpha = image.has_alpha();
    let expected_components = image.color_space().num_channels() as usize + usize::from(has_alpha);
    let pixel_count = u64::from(width)
        .checked_mul(u64::from(height))
        .ok_or_else(|| ImageError::TooLarge("JPEG 2000 pixel count overflow".into()))?;
    let native_bytes = pixel_count.saturating_mul(expected_components as u64);
    crate::check_memory_with(width, height, native_bytes, limits)?;

    let mut context = DecoderContext::default();
    let decoded = image
        .decode(&mut context)
        .map_err(|error| decode_error("decode error", error))?;
    let components = decoded.components().len();
    let raw = decoded
        .data_u8()
        .map_err(|error| decode_error("output error", error))?;
    let pixel_count = usize::try_from(pixel_count)
        .map_err(|_| ImageError::TooLarge("JPEG 2000 pixel count does not fit in memory".into()))?;
    if components == 0 || raw.len() != pixel_count.saturating_mul(components) {
        return Err(ImageError::Decode(format!(
            "JPEG 2000 produced {} bytes for {}x{} with {components} components",
            raw.len(),
            width,
            height
        )));
    }

    let mut rgba8 = Vec::with_capacity(pixel_count.saturating_mul(4));
    match (color, components) {
        (Jp2ColorKind::Gray, 1) => {
            for value in raw {
                rgba8.extend_from_slice(&[value, value, value, 255]);
            }
        }
        (Jp2ColorKind::Gray, 2) => {
            for pixel in raw.as_chunks::<2>().0 {
                let gray = pixel[0];
                rgba8.extend_from_slice(&[gray, gray, gray, pixel[1]]);
            }
        }
        (Jp2ColorKind::Rgb, 3) => {
            for pixel in raw.as_chunks::<3>().0 {
                rgba8.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
            }
        }
        (Jp2ColorKind::Rgb, 4) => {
            for pixel in raw.as_chunks::<4>().0 {
                rgba8.extend_from_slice(pixel);
            }
        }
        (Jp2ColorKind::Cmyk, 4) => {
            for pixel in raw.as_chunks::<4>().0 {
                let black = u16::from(pixel[3]);
                let channel = |value: u8| -> u8 {
                    let combined = u16::from(value).saturating_add(black).min(255);
                    255u8.saturating_sub(combined as u8)
                };
                rgba8.extend_from_slice(&[
                    channel(pixel[0]),
                    channel(pixel[1]),
                    channel(pixel[2]),
                    255,
                ]);
            }
        }
        _ => {
            return Err(ImageError::Unsupported(format!(
                "unsupported JPEG 2000 component layout: {components} components for {color:?}"
            )));
        }
    }

    Ok(DecodedImage::from_rgba8(
        width,
        height,
        rgba8,
        FormatKind::Jp2,
    ))
}

pub(crate) fn probe_header(bytes: &[u8]) -> HeaderInfo {
    let settings = DecodeSettings::default();
    let Ok(image) = Image::new(bytes, &settings) else {
        return HeaderInfo::default();
    };
    let has_alpha = image.has_alpha();
    let color = color_kind(image.color_space());
    let pixel_format = match color {
        Jp2ColorKind::Gray => Some(if has_alpha { "GrayAlpha" } else { "Gray" }),
        Jp2ColorKind::Rgb => Some(if has_alpha { "RGBA" } else { "RGB" }),
        Jp2ColorKind::Cmyk => Some(if has_alpha { "CMYKA" } else { "CMYK" }),
        Jp2ColorKind::Other => None,
    };
    HeaderInfo {
        width: Some(image.width()),
        height: Some(image.height()),
        bit_depth: Some(u32::from(image.original_bit_depth())),
        pixel_format: pixel_format.map(str::to_owned),
    }
}
