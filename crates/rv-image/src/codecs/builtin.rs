// SPDX-License-Identifier: GPL-3.0-only
//! The ten original image-crate formats plus shared image decoder glue.

use std::io::Cursor;

use image::{ColorType, DynamicImage, ImageFormat, ImageReader, Limits};
use rv_core::{ColorInfo, DecodedImage, FormatKind, ImageError, TransferFunction};

use crate::DecodeLimits;
use crate::color::{
    self, PngColorMetadata, f32_to_f16, linearize_sample, parse_png_color_metadata,
};
use crate::jpeg_guard::inspect_jpeg_integrity;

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
    if format == FormatKind::Jpeg {
        match inspect_jpeg_integrity(bytes) {
            integrity if integrity.is_fatal() => {
                return Err(ImageError::Decode(
                    "truncated JPEG: no complete MCU row could be decoded".into(),
                ));
            }
            integrity => {
                if let Some(warning) = integrity.warning() {
                    log::warn!("{warning}");
                }
            }
        }
    }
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
    decode_with_decoder_meta(decoder, format, limits, Some(bytes))
}

/// Shared post-header pipeline for any image::ImageDecoder.
pub(crate) fn decode_with_decoder<D: image::ImageDecoder>(
    decoder: D,
    format: FormatKind,
    limits: DecodeLimits,
) -> Result<DecodedImage, ImageError> {
    decode_with_decoder_meta(decoder, format, limits, None)
}

fn is_high_precision_color_type(color_type: ColorType) -> bool {
    matches!(
        color_type,
        ColorType::L16
            | ColorType::La16
            | ColorType::Rgb16
            | ColorType::Rgba16
            | ColorType::Rgb32F
            | ColorType::Rgba32F
    )
}

fn decoder_color_info(
    format: FormatKind,
    decoder_icc: Option<&[u8]>,
    png: &PngColorMetadata,
) -> ColorInfo {
    if format == FormatKind::Png {
        color::png_color_info(decoder_icc, png)
    } else if let Some(icc) = decoder_icc {
        color::color_info_from_icc_bytes(icc)
    } else {
        ColorInfo::srgb()
    }
}

fn decode_with_decoder_meta<D: image::ImageDecoder>(
    mut decoder: D,
    format: FormatKind,
    limits: DecodeLimits,
    source_bytes: Option<&[u8]>,
) -> Result<DecodedImage, ImageError> {
    let (width, height) = decoder.dimensions();
    crate::check_dimensions_with(width, height, limits)?;
    let color_type = decoder.color_type();
    let mut decoder_icc = match decoder.icc_profile() {
        Ok(profile) => profile,
        Err(error) => {
            log::warn!("failed to read embedded ICC profile: {error}");
            None
        }
    };
    if decoder_icc.is_none() && format == FormatKind::Tiff {
        decoder_icc = source_bytes.and_then(color::tiff_icc_profile);
    }
    let png_metadata = if format == FormatKind::Png {
        source_bytes
            .map(parse_png_color_metadata)
            .unwrap_or_default()
    } else {
        PngColorMetadata::default()
    };
    let source_color = decoder_color_info(format, decoder_icc.as_deref(), &png_metadata);
    let source_is_float = matches!(color_type, ColorType::Rgb32F | ColorType::Rgba32F);
    let high_precision = is_high_precision_color_type(color_type)
        || source_is_float
        || matches!(
            source_color.transfer,
            TransferFunction::Pq | TransferFunction::Hlg
        );
    let output_bpp = if high_precision { 8 } else { 4 };
    crate::check_memory_with_output(width, height, decoder.total_bytes(), output_bpp, limits)?;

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
    let (out_width, out_height) = (image.width(), image.height());
    let pixel_count =
        usize::try_from(u64::from(out_width).saturating_mul(u64::from(out_height)))
            .map_err(|_| ImageError::TooLarge("output buffer does not fit in memory".into()))?;

    if high_precision {
        let rgba32 = image.to_rgba32f();
        if rgba32.as_raw().len() != pixel_count.saturating_mul(4) {
            return Err(ImageError::Decode(
                "decoder produced an unexpected float RGBA buffer length".into(),
            ));
        }
        let word_count = pixel_count
            .checked_mul(4)
            .ok_or_else(|| ImageError::TooLarge("RGBA16F buffer does not fit in memory".into()))?;
        let mut words: Vec<u16> = Vec::new();
        words
            .try_reserve_exact(word_count)
            .map_err(|_| ImageError::TooLarge("cannot allocate RGBA16F output buffer".into()))?;
        let transfer = source_color.transfer;
        for pixel in rgba32.pixels() {
            words.push(f32_to_f16(linearize_sample(pixel[0], transfer)));
            words.push(f32_to_f16(linearize_sample(pixel[1], transfer)));
            words.push(f32_to_f16(linearize_sample(pixel[2], transfer)));
            words.push(f32_to_f16(alpha_linear(pixel[3])));
        }
        let is_hdr = source_color.is_hdr || source_is_float;
        let out_color = color::linear_color_info(source_color, is_hdr);
        return Ok(
            DecodedImage::from_rgba16f(out_width, out_height, words, format).with_color(out_color),
        );
    }

    let rgba = image.into_rgba8();
    let expected_len = pixel_count
        .checked_mul(4)
        .ok_or_else(|| ImageError::TooLarge("output buffer does not fit in memory".into()))?;
    if rgba.len() != expected_len {
        return Err(ImageError::Decode(format!(
            "decoded RGBA buffer has {} bytes, expected {expected_len}",
            rgba.len()
        )));
    }
    Ok(
        DecodedImage::from_rgba8(out_width, out_height, rgba.into_raw(), format)
            .with_color(source_color),
    )
}

fn alpha_linear(alpha: f32) -> f32 {
    if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else if alpha > 0.0 {
        1.0
    } else {
        0.0
    }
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

/// Header-only probe through image::ImageReader; never reads pixel data.
pub(crate) fn image_probe_header(bytes: &[u8], image_format: ImageFormat) -> HeaderInfo {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), image_format);
    reader.limits(decode_limits_for(DecodeLimits::DEFAULT));
    let Ok(decoder) = reader.into_decoder() else {
        return HeaderInfo::default();
    };
    header_info_from_decoder(&decoder)
}
