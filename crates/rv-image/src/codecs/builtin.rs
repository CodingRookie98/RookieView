// SPDX-License-Identifier: GPL-3.0-only
//! The ten original image-crate formats plus shared image decoder glue.

use std::io::Cursor;

use image::{ColorType, DynamicImage, ImageFormat, ImageReader, Limits};
use rv_core::{
    ColorInfo, DecodedImage, FormatKind, ImageError, MAX_ICC_PROFILE_BYTES, TransferFunction,
};

use crate::DecodeLimits;
use crate::color::{
    self, PngColorMetadata, extract_png_icc_chunk, f32_to_f16, linearize_sample,
    parse_png_color_metadata, parse_png_header,
};
use crate::color_metadata::{gif_icc_profile, jpeg_icc_profile, webp_icc_profile};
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
        match inspect_jpeg_integrity(bytes, limits) {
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
    if image_format == ImageFormat::Png {
        return decode_png_bounded(bytes, format, limits);
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), image_format);
    reader.limits(decode_limits_for(limits));
    let decoder = reader.into_decoder().map_err(crate::map_image_error)?;
    decode_with_decoder_meta(decoder, format, limits, Some(bytes), None, None)
}

struct PredecodedPng {
    icc: Option<Vec<u8>>,
    metadata: PngColorMetadata,
}

/// PNG path: validate dimensions/memory from IHDR first, then inflate iCCP under the
/// 4 MiB cap and strip it before the image-crate decoder sees the stream.
fn decode_png_bounded(
    bytes: &[u8],
    format: FormatKind,
    limits: DecodeLimits,
) -> Result<DecodedImage, ImageError> {
    let Some(header) = parse_png_header(bytes) else {
        let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
        reader.limits(decode_limits_for(limits));
        let decoder = reader.into_decoder().map_err(crate::map_image_error)?;
        return decode_with_decoder_meta(decoder, format, limits, Some(bytes), None, None);
    };
    crate::check_dimensions_with(header.width, header.height, limits)?;
    let metadata = parse_png_color_metadata(bytes);
    let cicp_high_precision = metadata.cicp.is_some_and(|cicp| {
        matches!(
            color::map_cicp_transfer(cicp.transfer),
            TransferFunction::Pq | TransferFunction::Hlg
        )
    });
    let likely_high_precision = header.is_sixteen_bit() || cicp_high_precision;
    let estimated_native_bytes = u64::from(header.width)
        .saturating_mul(u64::from(header.height))
        .saturating_mul(header.native_bytes_per_pixel());
    if likely_high_precision {
        crate::check_memory_with_float_conversion(
            header.width,
            header.height,
            estimated_native_bytes,
            16,
            limits,
        )?;
    } else {
        crate::check_memory_with_output(
            header.width,
            header.height,
            estimated_native_bytes,
            4,
            limits,
        )?;
    }

    let preflight = extract_png_icc_chunk(bytes);
    if let Some(warning) = &preflight.warning {
        log::warn!("{warning}");
    }
    let decoder_bytes: &[u8] = preflight.sanitized.as_deref().unwrap_or(bytes);
    let mut reader = ImageReader::with_format(Cursor::new(decoder_bytes), ImageFormat::Png);
    reader.limits(decode_limits_for(limits));
    let decoder = reader.into_decoder().map_err(crate::map_image_error)?;
    let mut predecoded = PredecodedPng {
        icc: preflight.icc,
        metadata,
    };
    decode_with_decoder_meta(
        decoder,
        format,
        limits,
        Some(bytes),
        Some(&mut predecoded),
        None,
    )
}

/// Shared post-header pipeline for codecs that extract a bounded color profile themselves.
pub(crate) fn decode_with_decoder_and_icc<D: image::ImageDecoder>(
    decoder: D,
    format: FormatKind,
    limits: DecodeLimits,
    icc: Option<Vec<u8>>,
) -> Result<DecodedImage, ImageError> {
    decode_with_decoder_meta(decoder, format, limits, None, None, icc)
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
    mut predecoded_png: Option<&mut PredecodedPng>,
    precomputed_icc: Option<Vec<u8>>,
) -> Result<DecodedImage, ImageError> {
    let (width, height) = decoder.dimensions();
    crate::check_dimensions_with(width, height, limits)?;
    let color_type = decoder.color_type();
    // Baseline memory precheck before touching untrusted ICC payloads.
    crate::check_memory_with_output(width, height, decoder.total_bytes(), 4, limits)?;
    let mut decoder_icc = if let Some(icc) = precomputed_icc {
        Some(icc)
    } else if let Some(pre) = predecoded_png.as_deref_mut() {
        pre.icc.take()
    } else if let Some(source) = source_bytes {
        let extracted = match format {
            FormatKind::Jpeg => jpeg_icc_profile(source),
            FormatKind::Webp => webp_icc_profile(source),
            FormatKind::Gif => gif_icc_profile(source),
            FormatKind::Tiff => Ok(color::tiff_icc_profile(source)),
            _ => Ok(None),
        };
        match extracted {
            Ok(icc) => icc,
            Err(warning) => {
                log::warn!("{warning}; falling back to sRGB");
                None
            }
        }
    } else {
        None
    };
    if decoder_icc
        .as_ref()
        .is_some_and(|icc| icc.len() > MAX_ICC_PROFILE_BYTES)
    {
        log::warn!(
            "embedded ICC profile exceeds {MAX_ICC_PROFILE_BYTES} bytes; falling back to sRGB"
        );
        decoder_icc = None;
    }
    let png_metadata = if let Some(pre) = predecoded_png.as_deref() {
        pre.metadata.clone()
    } else if format == FormatKind::Png {
        source_bytes
            .map(parse_png_color_metadata)
            .unwrap_or_default()
    } else {
        PngColorMetadata::default()
    };
    let mut source_color = decoder_color_info(format, decoder_icc.as_deref(), &png_metadata);
    if format == FormatKind::Jpeg
        && let Some(source) = source_bytes
    {
        source_color.gain_map = crate::gain_map::probe_jpeg_gain_map(source);
    }
    let source_is_float = matches!(color_type, ColorType::Rgb32F | ColorType::Rgba32F);
    let high_precision = is_high_precision_color_type(color_type)
        || source_is_float
        || matches!(
            source_color.transfer,
            TransferFunction::Pq | TransferFunction::Hlg
        );
    let output_bpp = if high_precision { 8 } else { 4 };
    if high_precision {
        crate::check_memory_with_float_conversion(
            width,
            height,
            decoder.total_bytes(),
            16,
            limits,
        )?;
    } else {
        crate::check_memory_with_output(width, height, decoder.total_bytes(), output_bpp, limits)?;
    }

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
