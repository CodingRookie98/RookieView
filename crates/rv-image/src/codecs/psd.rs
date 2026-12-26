// SPDX-License-Identifier: GPL-3.0-only
//! Adobe Photoshop (`.psd`) composite-preview decoder.
//!
//! Hard prechecks from `ADR-0010 §2.2 (A5)`:
//! * version must be 1 (PSB / version 2 is rejected);
//! * bit depth must be 8 (the `psd` crate panics on 16-bit RGB);
//! * every major section and the complete image-data section are length-checked
//!   (prevents panics on missing compatibility data and silent all-black truncation).
//!
//! `.psb` is intentionally not a declared extension.

use rv_core::{DecodedImage, FormatKind, ImageError};

use super::HeaderInfo;
use crate::DecodeLimits;

const PSD_HEADER_LEN: usize = 26;

fn be_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    let raw: [u8; 2] = bytes.get(offset..offset + 2)?.try_into().ok()?;
    Some(u16::from_be_bytes(raw))
}

fn be_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let raw: [u8; 4] = bytes.get(offset..offset + 4)?.try_into().ok()?;
    Some(u32::from_be_bytes(raw))
}

fn skip_length_prefixed_section(bytes: &[u8], offset: usize) -> Result<usize, ImageError> {
    let length = be_u32(bytes, offset)
        .ok_or_else(|| ImageError::Decode("truncated PSD section length".into()))?;
    let data_start = offset
        .checked_add(4)
        .ok_or_else(|| ImageError::Decode("PSD section offset overflow".into()))?;
    let end =
        data_start
            .checked_add(usize::try_from(length).map_err(|_| {
                ImageError::Decode("PSD section length does not fit in memory".into())
            })?)
            .ok_or_else(|| ImageError::Decode("PSD section length overflow".into()))?;
    if end > bytes.len() {
        return Err(ImageError::Decode(format!(
            "truncated PSD section: needs {end} bytes, got {}",
            bytes.len()
        )));
    }
    Ok(end)
}

fn validate_psd(bytes: &[u8], limits: DecodeLimits) -> Result<(u32, u32, usize), ImageError> {
    if bytes.len() < PSD_HEADER_LEN {
        return Err(ImageError::Decode("truncated PSD header".into()));
    }
    if bytes.get(0..4) != Some(b"8BPS".as_slice()) {
        return Err(ImageError::Decode("invalid PSD signature".into()));
    }
    let version =
        be_u16(bytes, 4).ok_or_else(|| ImageError::Decode("truncated PSD version".into()))?;
    match version {
        1 => {}
        2 => {
            return Err(ImageError::Unsupported(
                "PSB (PSD version 2) is not supported; only 8-bit PSD version 1 is accepted".into(),
            ));
        }
        other => {
            return Err(ImageError::Decode(format!("invalid PSD version {other}")));
        }
    }
    if bytes.get(6..12) != Some([0u8; 6].as_slice()) {
        return Err(ImageError::Decode(
            "invalid non-zero PSD reserved header bytes".into(),
        ));
    }
    let channels = be_u16(bytes, 12)
        .ok_or_else(|| ImageError::Decode("truncated PSD channel count".into()))?;
    if !(1..=56).contains(&channels) {
        return Err(ImageError::Decode(format!(
            "invalid PSD channel count {channels}"
        )));
    }
    let height =
        be_u32(bytes, 14).ok_or_else(|| ImageError::Decode("truncated PSD height".into()))?;
    let width =
        be_u32(bytes, 18).ok_or_else(|| ImageError::Decode("truncated PSD width".into()))?;
    crate::check_dimensions_with(width, height, limits)?;

    let depth =
        be_u16(bytes, 22).ok_or_else(|| ImageError::Decode("truncated PSD depth".into()))?;
    if depth != 8 {
        return Err(ImageError::Unsupported(format!(
            "PSD depth {depth} is not supported; only 8-bit PSD is accepted"
        )));
    }
    let color_mode =
        be_u16(bytes, 24).ok_or_else(|| ImageError::Decode("truncated PSD color mode".into()))?;
    let rgb_mode = match color_mode {
        3 => true,
        1 => false,
        other => {
            return Err(ImageError::Unsupported(format!(
                "PSD color mode {other} is not supported; only RGB and Grayscale are accepted"
            )));
        }
    };
    let valid_channels = if rgb_mode {
        matches!(channels, 3 | 4)
    } else {
        matches!(channels, 1 | 2)
    };
    if !valid_channels {
        return Err(ImageError::Unsupported(format!(
            "PSD color mode {color_mode} with {channels} channels is not supported"
        )));
    }

    let mut offset = PSD_HEADER_LEN;
    offset = skip_length_prefixed_section(bytes, offset)?; // color mode data
    offset = skip_length_prefixed_section(bytes, offset)?; // image resources
    offset = skip_length_prefixed_section(bytes, offset)?; // layer and mask info

    let image_data_start = offset;
    let compression =
        be_u16(bytes, offset).ok_or_else(|| ImageError::Decode("missing PSD image data".into()))?;
    let data_start = offset
        .checked_add(2)
        .ok_or_else(|| ImageError::Decode("PSD image data offset overflow".into()))?;
    let image_data = &bytes[data_start..];

    match compression {
        0 => {
            let expected = u64::from(width)
                .checked_mul(u64::from(height))
                .and_then(|pixels| pixels.checked_mul(u64::from(channels)))
                .ok_or_else(|| ImageError::Decode("PSD raw image size overflow".into()))?;
            if image_data.len() as u64 != expected {
                return Err(ImageError::Decode(format!(
                    "PSD raw image data length mismatch: expected {expected} bytes, got {}",
                    image_data.len()
                )));
            }
        }
        1 => {
            let row_count = usize::from(channels)
                .checked_mul(height as usize)
                .ok_or_else(|| ImageError::Decode("PSD RLE row count overflow".into()))?;
            let table_len = row_count
                .checked_mul(2)
                .ok_or_else(|| ImageError::Decode("PSD RLE table length overflow".into()))?;
            if image_data.len() < table_len {
                return Err(ImageError::Decode(format!(
                    "truncated PSD RLE row-count table: need {table_len} bytes, got {}",
                    image_data.len()
                )));
            }
            let mut rle_bytes = 0u64;
            for row in 0..row_count {
                let count = be_u16(image_data, row * 2)
                    .ok_or_else(|| ImageError::Decode("truncated PSD RLE row count".into()))?;
                rle_bytes = rle_bytes.saturating_add(u64::from(count));
            }
            let available = (image_data.len() - table_len) as u64;
            if available < rle_bytes {
                return Err(ImageError::Decode(format!(
                    "truncated PSD RLE image data: need {rle_bytes} bytes, got {available}"
                )));
            }
        }
        2 | 3 => {
            return Err(ImageError::Unsupported(format!(
                "PSD ZIP compression {compression} is not supported"
            )));
        }
        other => {
            return Err(ImageError::Decode(format!(
                "invalid PSD compression method {other}"
            )));
        }
    }

    let native_bytes = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(u64::from(channels));
    crate::check_memory_with(width, height, native_bytes, limits)?;
    Ok((width, height, image_data_start))
}

/// Strip color-mode, image-resources, and layer-and-mask sections before handing bytes to
/// `psd::Psd::from_bytes`. Those sections are unused for composite preview and `psd 0.3.5`
/// allocates `HashMap::with_capacity(count)` and recurses without bounds when parsing
/// `rid == 1050` descriptor blocks, which can trigger an uncatchable process abort.
fn sanitize_psd_for_composite(
    bytes: &[u8],
    image_data_start: usize,
) -> Result<Vec<u8>, ImageError> {
    let image_section = bytes
        .get(image_data_start..)
        .ok_or_else(|| ImageError::Decode("PSD image data offset out of bounds".into()))?;
    let total_len = PSD_HEADER_LEN
        .checked_add(12)
        .and_then(|n| n.checked_add(image_section.len()))
        .ok_or_else(|| ImageError::TooLarge("sanitized PSD buffer size overflow".into()))?;
    let mut sanitized = Vec::new();
    sanitized
        .try_reserve_exact(total_len)
        .map_err(|_| ImageError::TooLarge("cannot allocate sanitized PSD buffer".into()))?;
    sanitized.extend_from_slice(&bytes[..PSD_HEADER_LEN]);
    sanitized.extend_from_slice(&0u32.to_be_bytes()); // color mode data (unused for RGB/Gray)
    sanitized.extend_from_slice(&0u32.to_be_bytes()); // image resources (bypass rid=1050)
    sanitized.extend_from_slice(&0u32.to_be_bytes()); // layer and mask info (unused for composite)
    sanitized.extend_from_slice(image_section);
    Ok(sanitized)
}

pub(crate) fn decode(bytes: &[u8], limits: DecodeLimits) -> Result<DecodedImage, ImageError> {
    let (width, height, image_data_start) = validate_psd(bytes, limits)?;
    let sanitized = sanitize_psd_for_composite(bytes, image_data_start)?;
    let psd = psd::Psd::from_bytes(&sanitized)
        .map_err(|error| ImageError::Decode(format!("PSD parse error: {error}")))?;
    if psd.width() != width || psd.height() != height {
        return Err(ImageError::Decode(
            "PSD header dimensions diverged during parsing".into(),
        ));
    }
    let rgba8 = psd.rgba();
    let expected_len = usize::try_from(
        u64::from(width)
            .saturating_mul(u64::from(height))
            .saturating_mul(4),
    )
    .map_err(|_| ImageError::TooLarge("PSD output buffer does not fit in memory".into()))?;
    if rgba8.len() != expected_len {
        return Err(ImageError::Decode(format!(
            "PSD decoder produced {} RGBA bytes, expected {expected_len}",
            rgba8.len()
        )));
    }
    Ok(DecodedImage::from_rgba8(
        width,
        height,
        rgba8,
        FormatKind::Psd,
    ))
}

pub(crate) fn probe_header(bytes: &[u8]) -> HeaderInfo {
    if bytes.len() < PSD_HEADER_LEN || bytes.get(0..4) != Some(b"8BPS".as_slice()) {
        return HeaderInfo::default();
    }
    let Some(width) = be_u32(bytes, 18) else {
        return HeaderInfo::default();
    };
    let Some(height) = be_u32(bytes, 14) else {
        return HeaderInfo::default();
    };
    let channels = be_u16(bytes, 12);
    let depth = be_u16(bytes, 22).map(u32::from);
    let color_mode = be_u16(bytes, 24);
    let pixel_format = match color_mode {
        Some(3) => Some(if channels.is_some_and(|value| value >= 4) {
            "RGBA"
        } else {
            "RGB"
        }),
        Some(1) => Some(if channels.is_some_and(|value| value >= 2) {
            "GrayAlpha"
        } else {
            "Gray"
        }),
        Some(0) => Some("Bitmap"),
        Some(2) => Some("Indexed"),
        Some(4) => Some("CMYK"),
        Some(7) => Some("Multichannel"),
        Some(8) => Some("Duotone"),
        Some(9) => Some("Lab"),
        _ => None,
    };
    HeaderInfo {
        width: Some(width),
        height: Some(height),
        bit_depth: depth.filter(|depth| matches!(*depth, 1 | 8 | 16 | 32)),
        pixel_format: pixel_format.map(str::to_owned),
    }
}
