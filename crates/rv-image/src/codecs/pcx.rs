// SPDX-License-Identifier: GPL-3.0-only
//! ZSoft PCX (`.pcx`) decoder for 8-bit 3-plane RGB images.
//!
//! Paletted and 1/2/4-bit files are outside the tested subset and return a clear
//! [`ImageError::Unsupported`] instead of decoding to wrong colours.

use rv_core::{DecodedImage, FormatKind, ImageError};

use super::HeaderInfo;
use crate::DecodeLimits;

pub(crate) fn has_magic(bytes: &[u8]) -> bool {
    if bytes.len() < 4 {
        return false;
    }
    if bytes[0] != 0x0A {
        return false;
    }
    if !matches!(bytes[1], 0 | 2 | 3 | 4 | 5) {
        return false;
    }
    if !matches!(bytes[2], 0 | 1) {
        return false;
    }
    if !matches!(bytes[3], 1 | 2 | 4 | 8) {
        return false;
    }
    if bytes.len() >= 70 {
        let planes = bytes[65];
        let bytes_per_line = u16::from_le_bytes([bytes[66], bytes[67]]);
        if !(1..=4).contains(&planes) || bytes_per_line == 0 {
            return false;
        }
    }
    true
}

fn header_error(error: impl std::fmt::Display) -> ImageError {
    ImageError::Decode(format!("PCX header error: {error}"))
}

pub(crate) fn decode(bytes: &[u8], limits: DecodeLimits) -> Result<DecodedImage, ImageError> {
    // Parse header dimensions before `pcx::Reader::new` validates lane lengths so an
    // oversized header consistently reports TooLarge rather than a secondary header error.
    if bytes.len() < 128 {
        return Err(ImageError::Decode("truncated PCX header".into()));
    }
    let x_min = u16::from_le_bytes([bytes[4], bytes[5]]);
    let y_min = u16::from_le_bytes([bytes[6], bytes[7]]);
    let x_max = u16::from_le_bytes([bytes[8], bytes[9]]);
    let y_max = u16::from_le_bytes([bytes[10], bytes[11]]);
    let header_width = u32::from(x_max)
        .checked_sub(u32::from(x_min))
        .and_then(|value| value.checked_add(1))
        .ok_or_else(|| ImageError::Decode("invalid PCX X bounds".into()))?;
    let header_height = u32::from(y_max)
        .checked_sub(u32::from(y_min))
        .and_then(|value| value.checked_add(1))
        .ok_or_else(|| ImageError::Decode("invalid PCX Y bounds".into()))?;
    crate::check_dimensions_with(header_width, header_height, limits)?;

    let mut reader = pcx::Reader::from_mem(bytes).map_err(header_error)?;
    let (width, height) = reader.dimensions();
    let width_u32 = u32::from(width);
    let height_u32 = u32::from(height);
    crate::check_dimensions_with(width_u32, height_u32, limits)?;
    let width = usize::from(width);
    let height = usize::from(height);
    let native_bytes = (width as u64)
        .saturating_mul(height as u64)
        .saturating_mul(3);
    crate::check_memory_with(width_u32, height_u32, native_bytes, limits)?;

    if reader.is_paletted()
        || reader.header.bit_depth != 8
        || reader.header.number_of_color_planes != 3
    {
        return Err(ImageError::Unsupported(format!(
            "unsupported PCX variant: bit_depth={}, planes={}, paletted={} (only 8-bit 3-plane RGB is supported)",
            reader.header.bit_depth,
            reader.header.number_of_color_planes,
            reader.is_paletted()
        )));
    }

    let mut rgba8 = vec![0u8; width * height * 4];
    let mut row = vec![0u8; width * 3];
    for y in 0..height {
        reader
            .next_row_rgb(&mut row)
            .map_err(|error| ImageError::Decode(format!("PCX row {y} decode error: {error}")))?;
        let dest = &mut rgba8[y * width * 4..(y + 1) * width * 4];
        for x in 0..width {
            dest[x * 4] = row[x * 3];
            dest[x * 4 + 1] = row[x * 3 + 1];
            dest[x * 4 + 2] = row[x * 3 + 2];
            dest[x * 4 + 3] = 255;
        }
    }

    Ok(DecodedImage {
        width: width_u32,
        height: height_u32,
        rgba8,
        format: FormatKind::Pcx,
    })
}

pub(crate) fn probe_header(bytes: &[u8]) -> HeaderInfo {
    let Ok(reader) = pcx::Reader::from_mem(bytes) else {
        return HeaderInfo::default();
    };
    let (width, height) = reader.dimensions();
    let bit_depth = reader.header.bit_depth;
    let planes = reader.header.number_of_color_planes;
    let pixel_format = if bit_depth == 8 && planes == 3 && !reader.is_paletted() {
        Some("RGB")
    } else if reader.is_paletted() {
        Some("Indexed")
    } else if planes == 1 {
        Some("Gray")
    } else {
        None
    };
    HeaderInfo {
        width: Some(u32::from(width)),
        height: Some(u32::from(height)),
        bit_depth: Some(u32::from(bit_depth)),
        pixel_format: pixel_format.map(str::to_owned),
    }
}
