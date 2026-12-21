// SPDX-License-Identifier: GPL-3.0-only
//! AVIF (`.avif` / `.avifs`) decoder backed by `avif-decode` (`rav1d` with asm).
//!
//! The `ftyp` brands are validated against the declared format, and the `ispe` box is
//! parsed before `avif-decode` allocates pixel buffers so oversized dimensions are
//! rejected with [`ImageError::TooLarge`].

use avif_decode::Image as AvifImage;
use rv_core::{DecodedImage, FormatKind, ImageError};

use super::HeaderInfo;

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

fn ispe_dimensions(bytes: &[u8]) -> Result<(u32, u32), ImageError> {
    let mut dims = Vec::new();
    collect_ispe(bytes, 0, bytes.len(), 0, &mut dims)
        .map_err(|()| ImageError::Decode("malformed or truncated AVIF box layout".into()))?;
    if dims.is_empty() {
        return Err(ImageError::Decode(
            "AVIF ispe dimensions box missing".into(),
        ));
    }
    for &(width, height) in &dims {
        crate::check_dimensions(width, height)?;
        let native_bytes = u64::from(width)
            .saturating_mul(u64::from(height))
            .saturating_mul(4);
        crate::check_memory(width, height, native_bytes)?;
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

fn validate_meta_dimensions(label: &str, width: u32, height: u32) -> Result<(), ImageError> {
    crate::check_dimensions(width, height).map_err(|err| match err {
        ImageError::TooLarge(msg) => ImageError::TooLarge(format!("AVIF {label}: {msg}")),
        other => other,
    })?;
    let native_bytes = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(4);
    crate::check_memory(width, height, native_bytes).map_err(|err| match err {
        ImageError::TooLarge(msg) => ImageError::TooLarge(format!("AVIF {label}: {msg}")),
        other => other,
    })
}

/// Validate AV1 sequence-header dimensions inside the primary (and optional alpha) item
/// before invoking `avif-decode` / `rav1d`. Container `ispe` alone can be forged small while
/// the AV1 bitstream allocates multi-GB buffers inside `rav1d` (`frame_size_limit = 0`).
fn validate_bitstream_dimensions(bytes: &[u8]) -> Result<(), ImageError> {
    let mut cursor = std::io::Cursor::new(bytes);
    let avif = avif_parse::read_avif(&mut cursor)
        .map_err(|error| ImageError::Decode(format!("invalid AVIF container: {error}")))?;
    let primary = avif
        .primary_item_metadata()
        .map_err(|error| ImageError::Decode(format!("invalid AVIF primary stream: {error}")))?;
    validate_meta_dimensions(
        "primary AV1 stream",
        primary.max_frame_width.get(),
        primary.max_frame_height.get(),
    )?;
    if let Some(alpha) = avif
        .alpha_item_metadata()
        .map_err(|error| ImageError::Decode(format!("invalid AVIF alpha stream: {error}")))?
    {
        validate_meta_dimensions(
            "alpha AV1 stream",
            alpha.max_frame_width.get(),
            alpha.max_frame_height.get(),
        )?;
    }
    Ok(())
}

fn alloc_rgba_checked(
    width: usize,
    height: usize,
    pixel_count: usize,
) -> Result<(u32, u32, Vec<u8>), ImageError> {
    let width_u32 = u32::try_from(width)
        .map_err(|_| ImageError::TooLarge("AVIF width exceeds u32 range".into()))?;
    let height_u32 = u32::try_from(height)
        .map_err(|_| ImageError::TooLarge("AVIF height exceeds u32 range".into()))?;
    crate::check_dimensions(width_u32, height_u32)?;
    let expected_len = usize::try_from(
        u64::from(width_u32)
            .saturating_mul(u64::from(height_u32))
            .saturating_mul(4),
    )
    .map_err(|_| ImageError::TooLarge("AVIF output does not fit in memory".into()))?;
    let native_bytes = (pixel_count as u64).saturating_mul(4);
    crate::check_memory(width_u32, height_u32, native_bytes)?;
    let mut out = Vec::new();
    out.try_reserve_exact(expected_len)
        .map_err(|_| ImageError::TooLarge("cannot allocate AVIF RGBA output buffer".into()))?;
    Ok((width_u32, height_u32, out))
}

fn u16_to_u8(value: u16) -> u8 {
    ((u32::from(value) * 255 + 32_767) / 65_535) as u8
}

pub(crate) fn decode(bytes: &[u8]) -> Result<DecodedImage, ImageError> {
    let _expected_dims = ispe_dimensions(bytes)?;
    validate_bitstream_dimensions(bytes)?;
    let image = avif_decode::Decoder::from_avif(bytes)
        .and_then(|decoder| decoder.to_image())
        .map_err(map_avif_error)?;

    let (width, height, rgba8) = match image {
        AvifImage::Rgb8(img) => {
            let (width, height, mut out) =
                alloc_rgba_checked(img.width(), img.height(), img.pixels().len())?;
            for pixel in img.pixels() {
                out.extend_from_slice(&[pixel.r, pixel.g, pixel.b, 255]);
            }
            (width, height, out)
        }
        AvifImage::Rgba8(img) => {
            let (width, height, mut out) =
                alloc_rgba_checked(img.width(), img.height(), img.pixels().len())?;
            for pixel in img.pixels() {
                out.extend_from_slice(&[pixel.r, pixel.g, pixel.b, pixel.a]);
            }
            (width, height, out)
        }
        AvifImage::Gray8(img) => {
            let (width, height, mut out) =
                alloc_rgba_checked(img.width(), img.height(), img.pixels().len())?;
            for pixel in img.pixels() {
                let gray = pixel.value();
                out.extend_from_slice(&[gray, gray, gray, 255]);
            }
            (width, height, out)
        }
        AvifImage::Rgb16(img) => {
            let (width, height, mut out) =
                alloc_rgba_checked(img.width(), img.height(), img.pixels().len())?;
            for pixel in img.pixels() {
                out.extend_from_slice(&[
                    u16_to_u8(pixel.r),
                    u16_to_u8(pixel.g),
                    u16_to_u8(pixel.b),
                    255,
                ]);
            }
            (width, height, out)
        }
        AvifImage::Rgba16(img) => {
            let (width, height, mut out) =
                alloc_rgba_checked(img.width(), img.height(), img.pixels().len())?;
            for pixel in img.pixels() {
                out.extend_from_slice(&[
                    u16_to_u8(pixel.r),
                    u16_to_u8(pixel.g),
                    u16_to_u8(pixel.b),
                    u16_to_u8(pixel.a),
                ]);
            }
            (width, height, out)
        }
        AvifImage::Gray16(img) => {
            let (width, height, mut out) =
                alloc_rgba_checked(img.width(), img.height(), img.pixels().len())?;
            for pixel in img.pixels() {
                let gray = u16_to_u8(pixel.value());
                out.extend_from_slice(&[gray, gray, gray, 255]);
            }
            (width, height, out)
        }
    };

    let expected_len = usize::try_from(
        u64::from(width)
            .saturating_mul(u64::from(height))
            .saturating_mul(4),
    )
    .map_err(|_| ImageError::TooLarge("AVIF output does not fit in memory".into()))?;
    if rgba8.len() != expected_len {
        return Err(ImageError::Decode(format!(
            "AVIF decoder produced {} RGBA bytes, expected {expected_len}",
            rgba8.len()
        )));
    }
    Ok(DecodedImage {
        width,
        height,
        rgba8,
        format: FormatKind::Avif,
    })
}

pub(crate) fn probe_header(bytes: &[u8]) -> HeaderInfo {
    match ispe_dimensions(bytes) {
        Ok((width, height)) => HeaderInfo::with_dims(width, height),
        Err(_) => HeaderInfo::default(),
    }
}
