// SPDX-License-Identifier: GPL-3.0-only
//! AVIF (`.avif` / `.avifs`) decoder backed by `avif-decode` (`rav1d` with asm).
//!
//! The `ftyp` brands are validated against the declared format, and the `ispe` box is
//! parsed before `avif-decode` allocates pixel buffers so oversized dimensions are
//! rejected with [`ImageError::TooLarge`].

use avif_decode::Image as AvifImage;
use rv_core::{DecodedImage, FormatKind, ImageError};

use super::HeaderInfo;
use crate::DecodeLimits;
use crate::color::{
    avif_color_info, f32_to_f16, linear_color_info, linearize_sample, parse_avif_color_metadata,
};

static THUMB_AVIF_GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

const HEIF_BRANDS: [&[u8; 4]; 12] = [
    b"heic", b"heix", b"hevc", b"hevx", b"heif", b"hif1", b"mif1", b"msf1", b"heim", b"heis",
    b"hevm", b"hevs",
];

fn is_avif_brand(brand: &[u8]) -> bool {
    brand == b"avif" || brand == b"avis"
}

fn is_heif_brand(brand: &[u8]) -> bool {
    HEIF_BRANDS.iter().any(|candidate| &candidate[..] == brand)
}

/// Classify an ISO-BMFF `ftyp` box as AVIF, HEIF, or neither.
pub(crate) fn classify_ftyp(bytes: &[u8]) -> Option<FormatKind> {
    if bytes.len() < 12 || bytes.get(4..8) != Some(b"ftyp".as_slice()) {
        return None;
    }
    let major = bytes.get(8..12)?;
    let mut has_avif = is_avif_brand(major);
    let mut has_heif = is_heif_brand(major);
    let size = read_be_u32(bytes, 0)? as usize;
    let end = if size == 0 {
        bytes.len()
    } else {
        size.min(bytes.len())
    };
    let mut offset = 16usize;
    while offset + 4 <= end {
        let brand = bytes.get(offset..offset + 4)?;
        has_avif |= is_avif_brand(brand);
        has_heif |= is_heif_brand(brand);
        offset += 4;
    }
    if has_avif {
        Some(FormatKind::Avif)
    } else if has_heif {
        Some(FormatKind::Heif)
    } else {
        None
    }
}

fn read_be_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let raw: [u8; 4] = bytes.get(offset..offset + 4)?.try_into().ok()?;
    Some(u32::from_be_bytes(raw))
}

fn read_be_u64(bytes: &[u8], offset: usize) -> Option<u64> {
    let raw: [u8; 8] = bytes.get(offset..offset + 8)?.try_into().ok()?;
    Some(u64::from_be_bytes(raw))
}

fn box_kind(bytes: &[u8], offset: usize) -> Option<[u8; 4]> {
    let raw = bytes.get(offset..offset + 4)?;
    Some([raw[0], raw[1], raw[2], raw[3]])
}

fn collect_ispe(
    bytes: &[u8],
    start: usize,
    end: usize,
    depth: u8,
    out: &mut Vec<(u32, u32)>,
) -> Result<(), ()> {
    if depth > 8 {
        return Err(());
    }
    let mut pos = start;
    while pos + 8 <= end {
        let size32 = read_be_u32(bytes, pos).ok_or(())?;
        let kind = box_kind(bytes, pos + 4).ok_or(())?;
        let (size, header_len) = if size32 == 1 {
            let size64 = read_be_u64(bytes, pos + 8).ok_or(())?;
            let size = usize::try_from(size64).map_err(|_| ())?;
            (size, 16usize)
        } else if size32 == 0 {
            (end - pos, 8usize)
        } else {
            (usize::try_from(size32).map_err(|_| ())?, 8usize)
        };
        if size < header_len {
            return Err(());
        }
        let box_end = pos.checked_add(size).ok_or(())?;
        if box_end > end {
            return Err(());
        }
        let payload = pos + header_len;
        match kind {
            [b'm', b'e', b't', b'a'] => {
                // FullBox: 4-byte version/flags precedes child boxes.
                let children = payload.checked_add(4).ok_or(())?;
                if children > box_end {
                    return Err(());
                }
                collect_ispe(bytes, children, box_end, depth + 1, out)?;
            }
            [b'i', b'p', b'r', b'p'] | [b'i', b'p', b'c', b'o'] => {
                collect_ispe(bytes, payload, box_end, depth + 1, out)?;
            }
            [b'i', b's', b'p', b'e'] => {
                if box_end.saturating_sub(payload) < 12 {
                    return Err(());
                }
                let width = read_be_u32(bytes, payload + 4).ok_or(())?;
                let height = read_be_u32(bytes, payload + 8).ok_or(())?;
                out.push((width, height));
            }
            _ => {}
        }
        pos = box_end;
    }
    if pos == end { Ok(()) } else { Err(()) }
}

fn ispe_dimensions(bytes: &[u8], limits: DecodeLimits) -> Result<(u32, u32), ImageError> {
    let mut dims = Vec::new();
    collect_ispe(bytes, 0, bytes.len(), 0, &mut dims)
        .map_err(|()| ImageError::Decode("malformed or truncated AVIF box layout".into()))?;
    if dims.is_empty() {
        return Err(ImageError::Decode(
            "AVIF ispe dimensions box missing".into(),
        ));
    }
    for &(width, height) in &dims {
        crate::check_dimensions_with(width, height, limits)?;
        let native_bytes = u64::from(width)
            .saturating_mul(u64::from(height))
            .saturating_mul(4);
        crate::check_memory_with(width, height, native_bytes, limits)?;
    }
    Ok(dims[0])
}

fn map_avif_error(error: avif_decode::Error) -> ImageError {
    match error {
        avif_decode::Error::Unsupported(message) => {
            ImageError::Unsupported(format!("AVIF: {message}"))
        }
        other => ImageError::Decode(format!("AVIF decode error: {other}")),
    }
}

/// Conservative native decoder-plane bytes per pixel for AVIF memory prechecks.
pub(crate) fn avif_native_bytes_per_pixel(
    meta: &avif_parse::AV1Metadata,
    is_alpha_plane: bool,
    has_alpha: bool,
) -> u64 {
    let high_bit = meta.bit_depth > 8;
    let (sub_x, sub_y) = meta.chroma_subsampling;
    let yuv_bpp = if meta.monochrome {
        if high_bit { 2 } else { 1 }
    } else if sub_x && sub_y {
        if high_bit { 3 } else { 2 }
    } else if sub_x || sub_y {
        if high_bit { 4 } else { 2 }
    } else if high_bit {
        6
    } else {
        3
    };
    let out_bpp = if is_alpha_plane {
        if high_bit { 2 } else { 1 }
    } else if meta.monochrome {
        if has_alpha {
            if high_bit { 8 } else { 4 }
        } else if high_bit {
            2
        } else {
            1
        }
    } else if has_alpha {
        if high_bit { 8 } else { 4 }
    } else if high_bit {
        6
    } else {
        3
    };
    let aligned_copy_extra = if high_bit && !meta.monochrome {
        yuv_bpp
    } else {
        0
    };
    yuv_bpp + out_bpp + aligned_copy_extra
}

#[expect(
    clippy::too_many_arguments,
    reason = "AVIF precheck forwards label, dimensions, stream metadata, alpha flags, output bpp, and limits"
)]
fn validate_meta_dimensions(
    label: &str,
    width: u32,
    height: u32,
    meta: &avif_parse::AV1Metadata,
    is_alpha_plane: bool,
    has_alpha: bool,
    output_bytes_per_pixel: u64,
    limits: DecodeLimits,
) -> Result<(), ImageError> {
    crate::check_dimensions_with(width, height, limits).map_err(|err| match err {
        ImageError::TooLarge(msg) => ImageError::TooLarge(format!("AVIF {label}: {msg}")),
        other => other,
    })?;
    let native_bpp = avif_native_bytes_per_pixel(meta, is_alpha_plane, has_alpha);
    let native_bytes = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(native_bpp);
    crate::check_memory_with_output(width, height, native_bytes, output_bytes_per_pixel, limits)
        .map_err(|err| match err {
            ImageError::TooLarge(msg) => ImageError::TooLarge(format!("AVIF {label}: {msg}")),
            other => other,
        })
}

fn read_uleb128(bytes: &[u8]) -> Option<(usize, usize)> {
    let mut value = 0u64;
    for (idx, &byte) in bytes.iter().take(8).enumerate() {
        let chunk = u64::from(byte & 0x7F);
        let shift = (idx as u32) * 7;
        if shift >= 64 {
            return None;
        }
        value |= chunk.checked_shl(shift)?;
        if byte & 0x80 == 0 {
            if value > u32::MAX as u64 {
                return None;
            }
            return Some((usize::try_from(value).ok()?, idx + 1));
        }
    }
    None
}

/// Ensure an AV1 still-image item contains strictly size-delimited OBUs and exactly one
/// `OBU_SEQUENCE_HEADER` with `reduced_still_picture_header == 1`.
///
/// In `rav1d 1.1.0`, `reduced_still_picture_header == 1` forces `frame_size_override = false`,
/// and disallowing extra sequence headers prevents `state.seq_hdr` from being replaced mid-stream.
/// Because `avif-decode 3.0.0` does not set `Dav1dSettings.frame_size_limit`, this guarantees
/// allocated frame buffers never exceed the `max_frame_width`/`max_frame_height` checked below.
fn validate_av1_still_item(label: &str, bytes: &[u8]) -> Result<(), ImageError> {
    let mut pos = 0usize;
    let mut seq_hdr_count = 0usize;
    while pos < bytes.len() {
        let header = *bytes
            .get(pos)
            .ok_or_else(|| ImageError::Decode(format!("AVIF {label}: truncated OBU header")))?;
        pos += 1;
        if header & 0x80 != 0 {
            return Err(ImageError::Decode(format!(
                "AVIF {label}: invalid OBU forbidden bit"
            )));
        }
        let obu_type = (header >> 3) & 0x0F;
        let extension_flag = (header >> 2) & 1 != 0;
        let has_size_field = (header >> 1) & 1 != 0;
        if extension_flag {
            if pos >= bytes.len() {
                return Err(ImageError::Decode(format!(
                    "AVIF {label}: truncated OBU extension header"
                )));
            }
            pos += 1;
        }
        if !has_size_field {
            return Err(ImageError::Unsupported(format!(
                "AVIF {label}: unframed AV1 OBU without size field is not supported"
            )));
        }
        let (obu_size, size_bytes) = read_uleb128(&bytes[pos..])
            .ok_or_else(|| ImageError::Decode(format!("AVIF {label}: invalid OBU size")))?;
        pos = pos
            .checked_add(size_bytes)
            .ok_or_else(|| ImageError::Decode(format!("AVIF {label}: OBU offset overflow")))?;
        let payload_end = pos
            .checked_add(obu_size)
            .ok_or_else(|| ImageError::Decode(format!("AVIF {label}: OBU length overflow")))?;
        let payload = bytes
            .get(pos..payload_end)
            .ok_or_else(|| ImageError::Decode(format!("AVIF {label}: truncated OBU payload")))?;
        if obu_type == 1 {
            seq_hdr_count += 1;
            if seq_hdr_count > 1 {
                return Err(ImageError::Unsupported(format!(
                    "AVIF {label}: multiple AV1 sequence headers are not supported"
                )));
            }
            let first = *payload.first().ok_or_else(|| {
                ImageError::Decode(format!("AVIF {label}: empty AV1 sequence header"))
            })?;
            // Sequence header bits (MSB-first): seq_profile(3), still_picture(1),
            // reduced_still_picture_header(1).
            let reduced_still = (first >> 3) & 1 != 0;
            if !reduced_still {
                return Err(ImageError::Unsupported(format!(
                    "AVIF {label}: non-reduced AV1 sequence header is not supported"
                )));
            }
        }
        pos = payload_end;
    }
    if seq_hdr_count != 1 {
        return Err(ImageError::Decode(format!(
            "AVIF {label}: expected exactly one AV1 sequence header, found {seq_hdr_count}"
        )));
    }
    Ok(())
}

/// Validate AV1 sequence-header dimensions and single reduced still-picture framing inside
/// the primary (and optional alpha) item before invoking `avif-decode` / `rav1d`.
fn validate_bitstream_dimensions(
    bytes: &[u8],
    limits: DecodeLimits,
    hdr_rgba16f_output: bool,
) -> Result<(), ImageError> {
    let mut cursor = std::io::Cursor::new(bytes);
    let avif = avif_parse::read_avif(&mut cursor)
        .map_err(|error| ImageError::Decode(format!("invalid AVIF container: {error}")))?;
    validate_av1_still_item("primary AV1 stream", &avif.primary_item)?;
    let primary = avif
        .primary_item_metadata()
        .map_err(|error| ImageError::Decode(format!("invalid AVIF primary stream: {error}")))?;
    let has_alpha = avif.alpha_item.is_some();
    let primary_output_bpp = if primary.bit_depth > 8 || hdr_rgba16f_output {
        8
    } else {
        4
    };
    validate_meta_dimensions(
        "primary AV1 stream",
        primary.max_frame_width.get(),
        primary.max_frame_height.get(),
        &primary,
        false,
        has_alpha,
        primary_output_bpp,
        limits,
    )?;
    if let Some(alpha_bytes) = avif.alpha_item.as_deref() {
        validate_av1_still_item("alpha AV1 stream", alpha_bytes)?;
    }
    if let Some(alpha) = avif
        .alpha_item_metadata()
        .map_err(|error| ImageError::Decode(format!("invalid AVIF alpha stream: {error}")))?
    {
        validate_meta_dimensions(
            "alpha AV1 stream",
            alpha.max_frame_width.get(),
            alpha.max_frame_height.get(),
            &alpha,
            true,
            has_alpha,
            0,
            limits,
        )?;
    }
    Ok(())
}

fn alloc_rgba_checked(
    width: usize,
    height: usize,
    pixel_count: usize,
    native_bytes_per_pixel: u64,
    limits: DecodeLimits,
) -> Result<(u32, u32, Vec<u8>), ImageError> {
    let width_u32 = u32::try_from(width)
        .map_err(|_| ImageError::TooLarge("AVIF width exceeds u32 range".into()))?;
    let height_u32 = u32::try_from(height)
        .map_err(|_| ImageError::TooLarge("AVIF height exceeds u32 range".into()))?;
    crate::check_dimensions_with(width_u32, height_u32, limits)?;
    let expected_len = usize::try_from(
        u64::from(width_u32)
            .saturating_mul(u64::from(height_u32))
            .saturating_mul(4),
    )
    .map_err(|_| ImageError::TooLarge("AVIF output does not fit in memory".into()))?;
    let native_bytes = (pixel_count as u64).saturating_mul(native_bytes_per_pixel);
    crate::check_memory_with(width_u32, height_u32, native_bytes, limits)?;
    let mut out = Vec::new();
    out.try_reserve_exact(expected_len)
        .map_err(|_| ImageError::TooLarge("cannot allocate AVIF RGBA output buffer".into()))?;
    Ok((width_u32, height_u32, out))
}

enum AvifOutput {
    Rgba8(Vec<u8>),
    Rgba16F(Vec<u16>),
}

fn alloc_rgba16_checked(
    width: usize,
    height: usize,
    pixel_count: usize,
    native_bytes_per_pixel: u64,
    limits: DecodeLimits,
) -> Result<(u32, u32, Vec<u16>), ImageError> {
    let width_u32 = u32::try_from(width)
        .map_err(|_| ImageError::TooLarge("AVIF width exceeds u32 range".into()))?;
    let height_u32 = u32::try_from(height)
        .map_err(|_| ImageError::TooLarge("AVIF height exceeds u32 range".into()))?;
    crate::check_dimensions_with(width_u32, height_u32, limits)?;
    let expected_words = usize::try_from(
        u64::from(width_u32)
            .saturating_mul(u64::from(height_u32))
            .saturating_mul(4),
    )
    .map_err(|_| ImageError::TooLarge("AVIF output does not fit in memory".into()))?;
    let native_bytes = (pixel_count as u64).saturating_mul(native_bytes_per_pixel);
    crate::check_memory_with_output(width_u32, height_u32, native_bytes, 8, limits)?;
    let mut out = Vec::new();
    out.try_reserve_exact(expected_words)
        .map_err(|_| ImageError::TooLarge("cannot allocate AVIF RGBA16F output buffer".into()))?;
    Ok((width_u32, height_u32, out))
}

fn push_linear_f16(words: &mut Vec<u16>, r: f32, g: f32, b: f32, alpha: f32) {
    words.push(f32_to_f16(r));
    words.push(f32_to_f16(g));
    words.push(f32_to_f16(b));
    words.push(f32_to_f16(if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        0.0
    }));
}

pub(crate) fn decode(bytes: &[u8], limits: DecodeLimits) -> Result<DecodedImage, ImageError> {
    let _expected_dims = ispe_dimensions(bytes, limits)?;
    let color_metadata = parse_avif_color_metadata(bytes);
    let source_color = avif_color_info(&color_metadata);
    validate_bitstream_dimensions(bytes, limits, source_color.is_hdr)?;
    let source_transfer = source_color.transfer;
    let image = if limits.serialize_avif {
        let _guard = match THUMB_AVIF_GATE.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        avif_decode::Decoder::from_avif(bytes)
            .and_then(|decoder| decoder.to_image())
            .map_err(map_avif_error)?
    } else {
        avif_decode::Decoder::from_avif(bytes)
            .and_then(|decoder| decoder.to_image())
            .map_err(map_avif_error)?
    };

    let (width, height, output) = match image {
        AvifImage::Rgb8(img) => {
            if source_color.is_hdr {
                let (width, height, mut out) =
                    alloc_rgba16_checked(img.width(), img.height(), img.pixels().len(), 3, limits)?;
                for pixel in img.pixels() {
                    let r = linearize_sample(f32::from(pixel.r) / 255.0, source_transfer);
                    let g = linearize_sample(f32::from(pixel.g) / 255.0, source_transfer);
                    let b = linearize_sample(f32::from(pixel.b) / 255.0, source_transfer);
                    push_linear_f16(&mut out, r, g, b, 1.0);
                }
                (width, height, AvifOutput::Rgba16F(out))
            } else {
                let (width, height, mut out) =
                    alloc_rgba_checked(img.width(), img.height(), img.pixels().len(), 3, limits)?;
                for pixel in img.pixels() {
                    out.extend_from_slice(&[pixel.r, pixel.g, pixel.b, 255]);
                }
                (width, height, AvifOutput::Rgba8(out))
            }
        }
        AvifImage::Rgba8(img) => {
            if source_color.is_hdr {
                let (width, height, mut out) =
                    alloc_rgba16_checked(img.width(), img.height(), img.pixels().len(), 4, limits)?;
                for pixel in img.pixels() {
                    let r = linearize_sample(f32::from(pixel.r) / 255.0, source_transfer);
                    let g = linearize_sample(f32::from(pixel.g) / 255.0, source_transfer);
                    let b = linearize_sample(f32::from(pixel.b) / 255.0, source_transfer);
                    push_linear_f16(&mut out, r, g, b, f32::from(pixel.a) / 255.0);
                }
                (width, height, AvifOutput::Rgba16F(out))
            } else {
                let (width, height, mut out) =
                    alloc_rgba_checked(img.width(), img.height(), img.pixels().len(), 4, limits)?;
                for pixel in img.pixels() {
                    out.extend_from_slice(&[pixel.r, pixel.g, pixel.b, pixel.a]);
                }
                (width, height, AvifOutput::Rgba8(out))
            }
        }
        AvifImage::Gray8(img) => {
            if source_color.is_hdr {
                let (width, height, mut out) =
                    alloc_rgba16_checked(img.width(), img.height(), img.pixels().len(), 1, limits)?;
                for pixel in img.pixels() {
                    let gray = linearize_sample(f32::from(pixel.value()) / 255.0, source_transfer);
                    push_linear_f16(&mut out, gray, gray, gray, 1.0);
                }
                (width, height, AvifOutput::Rgba16F(out))
            } else {
                let (width, height, mut out) =
                    alloc_rgba_checked(img.width(), img.height(), img.pixels().len(), 1, limits)?;
                for pixel in img.pixels() {
                    let gray = pixel.value();
                    out.extend_from_slice(&[gray, gray, gray, 255]);
                }
                (width, height, AvifOutput::Rgba8(out))
            }
        }
        AvifImage::Rgb16(img) => {
            let (width, height, mut out) =
                alloc_rgba16_checked(img.width(), img.height(), img.pixels().len(), 6, limits)?;
            for pixel in img.pixels() {
                let r = linearize_sample(f32::from(pixel.r) / 65_535.0, source_transfer);
                let g = linearize_sample(f32::from(pixel.g) / 65_535.0, source_transfer);
                let b = linearize_sample(f32::from(pixel.b) / 65_535.0, source_transfer);
                push_linear_f16(&mut out, r, g, b, 1.0);
            }
            (width, height, AvifOutput::Rgba16F(out))
        }
        AvifImage::Rgba16(img) => {
            let (width, height, mut out) =
                alloc_rgba16_checked(img.width(), img.height(), img.pixels().len(), 8, limits)?;
            for pixel in img.pixels() {
                let r = linearize_sample(f32::from(pixel.r) / 65_535.0, source_transfer);
                let g = linearize_sample(f32::from(pixel.g) / 65_535.0, source_transfer);
                let b = linearize_sample(f32::from(pixel.b) / 65_535.0, source_transfer);
                push_linear_f16(&mut out, r, g, b, f32::from(pixel.a) / 65_535.0);
            }
            (width, height, AvifOutput::Rgba16F(out))
        }
        AvifImage::Gray16(img) => {
            let (width, height, mut out) =
                alloc_rgba16_checked(img.width(), img.height(), img.pixels().len(), 2, limits)?;
            for pixel in img.pixels() {
                let gray = linearize_sample(f32::from(pixel.value()) / 65_535.0, source_transfer);
                push_linear_f16(&mut out, gray, gray, gray, 1.0);
            }
            (width, height, AvifOutput::Rgba16F(out))
        }
    };

    let pixel_count = usize::try_from(u64::from(width).saturating_mul(u64::from(height)))
        .map_err(|_| ImageError::TooLarge("AVIF output does not fit in memory".into()))?;
    match output {
        AvifOutput::Rgba8(rgba8) => {
            let expected_len = pixel_count
                .checked_mul(4)
                .ok_or_else(|| ImageError::TooLarge("AVIF output does not fit in memory".into()))?;
            if rgba8.len() != expected_len {
                return Err(ImageError::Decode(format!(
                    "AVIF decoder produced {} RGBA bytes, expected {expected_len}",
                    rgba8.len()
                )));
            }
            Ok(
                DecodedImage::from_rgba8(width, height, rgba8, FormatKind::Avif)
                    .with_color(source_color),
            )
        }
        AvifOutput::Rgba16F(words) => {
            let expected_words = pixel_count
                .checked_mul(4)
                .ok_or_else(|| ImageError::TooLarge("AVIF output does not fit in memory".into()))?;
            if words.len() != expected_words {
                return Err(ImageError::Decode(format!(
                    "AVIF decoder produced {} RGBA16F words, expected {expected_words}",
                    words.len()
                )));
            }
            let out_color = linear_color_info(source_color, true);
            Ok(
                DecodedImage::from_rgba16f(width, height, words, FormatKind::Avif)
                    .with_color(out_color),
            )
        }
    }
}

pub(crate) fn probe_header(bytes: &[u8]) -> HeaderInfo {
    match ispe_dimensions(bytes, DecodeLimits::DEFAULT) {
        Ok((width, height)) => HeaderInfo::with_dims(width, height),
        Err(_) => HeaderInfo::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::{avif_native_bytes_per_pixel, read_uleb128, validate_av1_still_item};
    use avif_parse::AV1Metadata;
    use rv_core::ImageError;

    fn push_bits(bits: &mut Vec<u8>, value: u32, count: usize) {
        for shift in (0..count).rev() {
            bits.push(((value >> shift) & 1) as u8);
        }
    }

    fn pack_bits(bits: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; bits.len().div_ceil(8)];
        for (index, &bit) in bits.iter().enumerate() {
            if bit != 0 {
                out[index / 8] |= 1 << (7 - (index % 8));
            }
        }
        out
    }

    fn seq_hdr_obu(bits: &[u8]) -> Vec<u8> {
        let payload = pack_bits(bits);
        assert!(
            payload.len() < 128,
            "test OBU payload must fit one-byte LEB128"
        );
        let mut obu = vec![0x0A, payload.len() as u8];
        obu.extend_from_slice(&payload);
        obu
    }

    fn seq_hdr_8bit_420() -> Vec<u8> {
        let mut bits = Vec::new();
        push_bits(&mut bits, 0, 3); // seq_profile = 0
        push_bits(&mut bits, 1, 1); // still_picture
        push_bits(&mut bits, 1, 1); // reduced_still_picture_header
        push_bits(&mut bits, 0, 5); // seq_level_idx
        push_bits(&mut bits, 3, 4); // frame_width_bits_minus_1 = 3
        push_bits(&mut bits, 3, 4); // frame_height_bits_minus_1 = 3
        push_bits(&mut bits, 15, 4); // max_frame_width = 16
        push_bits(&mut bits, 15, 4); // max_frame_height = 16
        push_bits(&mut bits, 0, 1); // use_128x128_superblock
        push_bits(&mut bits, 0, 1); // enable_filter_intra
        push_bits(&mut bits, 0, 1); // enable_intra_edge_filter
        push_bits(&mut bits, 0, 1); // enable_superres
        push_bits(&mut bits, 0, 1); // enable_cdef
        push_bits(&mut bits, 0, 1); // enable_restoration
        push_bits(&mut bits, 0, 1); // high_bitdepth = false
        push_bits(&mut bits, 0, 1); // monochrome = false
        push_bits(&mut bits, 0, 1); // color_description_present_flag
        push_bits(&mut bits, 0, 1); // color_range
        push_bits(&mut bits, 0, 2); // chroma_sample_position
        push_bits(&mut bits, 0, 1); // separate_uv_delta_q
        push_bits(&mut bits, 0, 1); // film_grain_params_present
        seq_hdr_obu(&bits)
    }

    fn seq_hdr_12bit_444() -> Vec<u8> {
        let mut bits = Vec::new();
        push_bits(&mut bits, 2, 3); // seq_profile = 2
        push_bits(&mut bits, 1, 1); // still_picture
        push_bits(&mut bits, 1, 1); // reduced_still_picture_header
        push_bits(&mut bits, 0, 5); // seq_level_idx
        push_bits(&mut bits, 3, 4); // frame_width_bits_minus_1 = 3
        push_bits(&mut bits, 3, 4); // frame_height_bits_minus_1 = 3
        push_bits(&mut bits, 15, 4); // max_frame_width = 16
        push_bits(&mut bits, 15, 4); // max_frame_height = 16
        push_bits(&mut bits, 0, 1); // use_128x128_superblock
        push_bits(&mut bits, 0, 1); // enable_filter_intra
        push_bits(&mut bits, 0, 1); // enable_intra_edge_filter
        push_bits(&mut bits, 0, 1); // enable_superres
        push_bits(&mut bits, 0, 1); // enable_cdef
        push_bits(&mut bits, 0, 1); // enable_restoration
        push_bits(&mut bits, 1, 1); // high_bitdepth = true
        push_bits(&mut bits, 1, 1); // twelve_bit = true
        push_bits(&mut bits, 0, 1); // monochrome = false
        push_bits(&mut bits, 0, 1); // color_description_present_flag
        push_bits(&mut bits, 0, 1); // color_range
        push_bits(&mut bits, 0, 1); // chroma_subsampling_x = false
        push_bits(&mut bits, 0, 1); // separate_uv_delta_q
        push_bits(&mut bits, 0, 1); // film_grain_params_present
        seq_hdr_obu(&bits)
    }

    #[test]
    fn av1_still_item_validator_rejects_malformed_obus() {
        assert!(matches!(
            validate_av1_still_item("test", &[0x80]),
            Err(ImageError::Decode(_))
        ));
        assert!(matches!(
            validate_av1_still_item("test", &[0x0E]),
            Err(ImageError::Decode(_))
        ));
        assert!(matches!(
            validate_av1_still_item("test", &[0x08]),
            Err(ImageError::Unsupported(_))
        ));
        let mut overlong = vec![0x0A];
        overlong.extend_from_slice(&[0x80; 9]);
        assert!(matches!(
            validate_av1_still_item("test", &overlong),
            Err(ImageError::Decode(_))
        ));
        assert!(matches!(
            validate_av1_still_item("test", &[0x0A, 0xFF, 0xFF, 0xFF, 0xFF, 0x10]),
            Err(ImageError::Decode(_))
        ));
        assert!(matches!(
            validate_av1_still_item("test", &[0x0A, 0x05, 0x00]),
            Err(ImageError::Decode(_))
        ));
        assert!(matches!(
            validate_av1_still_item("test", &[0x0A, 0x00]),
            Err(ImageError::Decode(_))
        ));
        assert!(matches!(
            validate_av1_still_item("test", &[0x7A, 0x00]),
            Err(ImageError::Decode(_))
        ));
        let valid = [0x0A, 0x01, 0x18, 0x7A, 0x00];
        assert!(validate_av1_still_item("test", &valid).is_ok());
        assert_eq!(read_uleb128(&[0x80; 9]), None);
        assert_eq!(read_uleb128(&[0xFF, 0xFF, 0xFF, 0xFF, 0x10]), None);
    }

    #[test]
    fn avif_native_bytes_per_pixel_accounts_for_high_bit_depth_and_alpha() {
        let meta_8bit_420 = AV1Metadata::parse_av1_bitstream(&seq_hdr_8bit_420())
            .expect("parse 8-bit 4:2:0 metadata");
        assert_eq!(meta_8bit_420.bit_depth, 8);
        assert_eq!(meta_8bit_420.chroma_subsampling, (true, true));
        assert!(!meta_8bit_420.monochrome);
        let meta_12bit_444 = AV1Metadata::parse_av1_bitstream(&seq_hdr_12bit_444())
            .expect("parse 12-bit 4:4:4 metadata");
        assert_eq!(meta_12bit_444.bit_depth, 12);
        assert_eq!(meta_12bit_444.chroma_subsampling, (false, false));
        assert!(!meta_12bit_444.monochrome);

        let bpp_8bit = avif_native_bytes_per_pixel(&meta_8bit_420, false, true);
        let bpp_12bit_alpha = avif_native_bytes_per_pixel(&meta_12bit_444, false, true);
        assert!(
            bpp_8bit < bpp_12bit_alpha,
            "8-bit 4:2:0 ({bpp_8bit}) must cost less than 12-bit 4:4:4 + alpha ({bpp_12bit_alpha})"
        );
        assert_eq!(avif_native_bytes_per_pixel(&meta_8bit_420, false, false), 5);
        assert_eq!(bpp_12bit_alpha, 20);
        assert_eq!(avif_native_bytes_per_pixel(&meta_12bit_444, true, true), 14);

        let mut mono12 = meta_12bit_444;
        mono12.monochrome = true;
        assert_eq!(avif_native_bytes_per_pixel(&mono12, false, true), 10);
        assert_eq!(avif_native_bytes_per_pixel(&mono12, false, false), 4);
        assert_eq!(avif_native_bytes_per_pixel(&mono12, true, true), 4);
    }
}
