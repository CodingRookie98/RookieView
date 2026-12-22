// SPDX-License-Identifier: GPL-3.0-only
//! The ten original `image`-crate formats plus shared `image` decoder glue.

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use rv_core::{DecodedImage, FormatKind, ImageError};

use crate::DecodeLimits;

use super::HeaderInfo;
use super::header_info_from_decoder;

pub(crate) const TGA_FOOTER_SIGNATURE: &[u8; 18] = b"TRUEVISION-XFILE.\0";

pub(crate) fn has_tga_footer(bytes: &[u8]) -> bool {
    bytes.len() >= 26 && &bytes[bytes.len() - 18..] == TGA_FOOTER_SIGNATURE
}

fn image_format(format: FormatKind) -> Option<ImageFormat> {
    match format {
        FormatKind::Png => Some(ImageFormat::Png),
        FormatKind::Jpeg => Some(ImageFormat::Jpeg),
        FormatKind::Bmp => Some(ImageFormat::Bmp),
        FormatKind::Webp => Some(ImageFormat::WebP),
        FormatKind::Gif => Some(ImageFormat::Gif),
        FormatKind::Tiff => Some(ImageFormat::Tiff),
        FormatKind::Ico => Some(ImageFormat::Ico),
        FormatKind::Tga => Some(ImageFormat::Tga),
        FormatKind::Qoi => Some(ImageFormat::Qoi),
        FormatKind::Pnm => Some(ImageFormat::Pnm),
        _ => None,
    }
}

pub(crate) fn decode_limits_for(limits: DecodeLimits) -> Limits {
    let mut image_limits = Limits::default();
    image_limits.max_image_width = Some(limits.max_dimension);
    image_limits.max_image_height = Some(limits.max_dimension);
    image_limits.max_alloc = Some(limits.max_decode_alloc);
    image_limits
}

pub(crate) fn decode(
    bytes: &[u8],
    format: FormatKind,
    limits: DecodeLimits,
) -> Result<DecodedImage, ImageError> {
    let Some(image_format) = image_format(format) else {
        return Err(ImageError::Unsupported(format!(
            "no built-in decoder for {format:?}"
        )));
    };
    decode_with_image_format(bytes, format, image_format, limits)
}

/// Decode an image-crate format with dimension/memory prechecks before pixel allocation.
pub(crate) fn decode_with_image_format(
    bytes: &[u8],
    format: FormatKind,
    image_format: ImageFormat,
    limits: DecodeLimits,
) -> Result<DecodedImage, ImageError> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), image_format);
    reader.limits(decode_limits_for(limits));
    let decoder = reader.into_decoder().map_err(crate::map_image_error)?;
    decode_with_decoder(decoder, format, limits)
}

/// Shared post-header pipeline for any `image::ImageDecoder`:
/// precheck dimensions/memory, read pixels, apply EXIF orientation, and validate RGBA length.
pub(crate) fn decode_with_decoder<D: image::ImageDecoder>(
    mut decoder: D,
    format: FormatKind,
    limits: DecodeLimits,
) -> Result<DecodedImage, ImageError> {
    let (width, height) = decoder.dimensions();
    crate::check_dimensions_with(width, height, limits)?;
    crate::check_memory_with(width, height, decoder.total_bytes(), limits)?;

    let orientation = decoder.orientation().map_err(crate::map_image_error)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(crate::map_image_error)?;
    if image.width() != width || image.height() != height {
        return Err(ImageError::Decode(format!(
            "decoder reported {width}x{height} but produced {}x{}",
            image.width(),
            image.height()
        )));
    }
    image.apply_orientation(orientation);

    let rgba = image.into_rgba8();
    let (out_width, out_height) = rgba.dimensions();
    let expected_len = usize::try_from(
        u64::from(out_width)
            .saturating_mul(u64::from(out_height))
            .saturating_mul(4),
    )
    .map_err(|_| ImageError::TooLarge("output buffer does not fit in memory".into()))?;
    if rgba.len() != expected_len {
        return Err(ImageError::Decode(format!(
            "decoded RGBA buffer has {} bytes, expected {expected_len}",
            rgba.len()
        )));
    }
    Ok(DecodedImage {
        width: out_width,
        height: out_height,
        rgba8: rgba.into_raw(),
        format,
    })
}

pub(crate) fn validate_tga_header(bytes: &[u8]) -> Result<(), ImageError> {
    if bytes.len() < 18 {
        return Err(ImageError::Decode("truncated TGA header".into()));
    }
    let map_type = bytes[1];
    let image_type = bytes[2];
    let map_entry_size = bytes[7];
    let width = u16::from_le_bytes([bytes[12], bytes[13]]);
    let height = u16::from_le_bytes([bytes[14], bytes[15]]);
    let pixel_depth = bytes[16];
    let image_desc = bytes[17];

    if !matches!(map_type, 0 | 1) {
        return Err(ImageError::Decode("invalid TGA color map type".into()));
    }
    if !matches!(image_type, 1 | 2 | 3 | 9 | 10 | 11) {
        return Err(ImageError::Decode("invalid TGA image type".into()));
    }
    let is_color_mapped = matches!(image_type, 1 | 9);
    if is_color_mapped && map_type != 1 {
        return Err(ImageError::Decode(
            "color-mapped TGA missing color map".into(),
        ));
    }
    if map_type == 1 && !matches!(map_entry_size, 15 | 16 | 24 | 32) {
        return Err(ImageError::Decode(
            "invalid TGA color map entry size".into(),
        ));
    }
    if width == 0 || height == 0 {
        return Err(ImageError::Decode("invalid zero TGA dimensions".into()));
    }
    if !matches!(pixel_depth, 8 | 15 | 16 | 24 | 32) {
        return Err(ImageError::Decode("invalid TGA pixel depth".into()));
    }
    if (image_desc & 0b1100_0000) != 0 {
        return Err(ImageError::Decode(
            "invalid TGA image descriptor bits".into(),
        ));
    }
    Ok(())
}

pub(crate) fn probe_header(bytes: &[u8], format: FormatKind) -> HeaderInfo {
    match image_format(format) {
        Some(image_format) => image_probe_header(bytes, image_format),
        None => HeaderInfo::default(),
    }
}

/// Header-only probe through `image::ImageReader`; never reads pixel data.
pub(crate) fn image_probe_header(bytes: &[u8], image_format: ImageFormat) -> HeaderInfo {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), image_format);
    reader.limits(decode_limits_for(DecodeLimits::DEFAULT));
    let Ok(decoder) = reader.into_decoder() else {
        return HeaderInfo::default();
    };
    header_info_from_decoder(&decoder)
}
