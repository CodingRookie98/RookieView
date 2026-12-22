// SPDX-License-Identifier: GPL-3.0-only
//! DirectDraw Surface (`.dds`) decoder.
//!
//! Strictly limited to DXT1/DXT3/DXT5 and DX10 BC1-BC3 (cubemap: first face only).
//! Unsupported subformats surface as [`ImageError::Unsupported`].

use image::ImageFormat;
use rv_core::{DecodedImage, FormatKind, ImageError};

use super::HeaderInfo;
use super::builtin::decode_with_image_format;
use crate::DecodeLimits;

const DDS_HEADER_MIN_LEN: usize = 128;
const DDS_DX10_HEADER_LEN: usize = 148;
const DDSD_REQUIRED_FLAGS: u32 = 0x1 | 0x2 | 0x4 | 0x1000;
const DDPF_FOURCC: u32 = 0x4;

struct DdsFields {
    width: u32,
    height: u32,
    flags: u32,
    pf_size: u32,
    pf_flags: u32,
    fourcc: [u8; 4],
    dxgi_format: Option<u32>,
}

fn le_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let raw: [u8; 4] = bytes.get(offset..offset + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(raw))
}

fn parse_fields(bytes: &[u8]) -> Result<DdsFields, ImageError> {
    if bytes.len() < DDS_HEADER_MIN_LEN {
        return Err(ImageError::Decode("truncated DDS header".into()));
    }
    if bytes.get(0..4) != Some(b"DDS ".as_slice()) {
        return Err(ImageError::Decode("missing DDS signature".into()));
    }
    let header_size =
        le_u32(bytes, 4).ok_or_else(|| ImageError::Decode("truncated DDS header size".into()))?;
    if header_size != 124 {
        return Err(ImageError::Decode(format!(
            "invalid DDS header size {header_size}"
        )));
    }
    let flags = le_u32(bytes, 8).ok_or_else(|| ImageError::Decode("truncated DDS flags".into()))?;
    let height =
        le_u32(bytes, 12).ok_or_else(|| ImageError::Decode("truncated DDS height".into()))?;
    let width =
        le_u32(bytes, 16).ok_or_else(|| ImageError::Decode("truncated DDS width".into()))?;
    let pf_size = le_u32(bytes, 76)
        .ok_or_else(|| ImageError::Decode("truncated DDS pixel format size".into()))?;
    let pf_flags = le_u32(bytes, 80)
        .ok_or_else(|| ImageError::Decode("truncated DDS pixel format flags".into()))?;
    let fourcc_slice = bytes
        .get(84..88)
        .ok_or_else(|| ImageError::Decode("truncated DDS FourCC".into()))?;
    let fourcc = [
        fourcc_slice[0],
        fourcc_slice[1],
        fourcc_slice[2],
        fourcc_slice[3],
    ];
    let dxgi_format = if &fourcc == b"DX10" {
        if bytes.len() < DDS_DX10_HEADER_LEN {
            return Err(ImageError::Decode("truncated DDS DX10 header".into()));
        }
        Some(
            le_u32(bytes, 128)
                .ok_or_else(|| ImageError::Decode("truncated DDS DXGI format".into()))?,
        )
    } else {
        None
    };
    Ok(DdsFields {
        width,
        height,
        flags,
        pf_size,
        pf_flags,
        fourcc,
        dxgi_format,
    })
}

fn classify(fields: &DdsFields) -> Result<&'static str, ImageError> {
    if fields.pf_size != 32 {
        return Err(ImageError::Decode(format!(
            "invalid DDS pixel format size {}",
            fields.pf_size
        )));
    }
    if fields.pf_flags & DDPF_FOURCC == 0 {
        return Err(ImageError::Unsupported(
            "uncompressed DDS pixel formats are not supported; only DXT1/DXT3/DXT5 and DX10 BC1-BC3 are supported".into(),
        ));
    }
    match &fields.fourcc {
        b"DXT1" => Ok("DXT1"),
        b"DXT3" => Ok("DXT3"),
        b"DXT5" => Ok("DXT5"),
        b"DX10" => match fields.dxgi_format {
            Some(70..=72) => Ok("BC1"),
            Some(73..=75) => Ok("BC2"),
            Some(76..=78) => Ok("BC3"),
            Some(format) => Err(ImageError::Unsupported(format!(
                "unsupported DDS DXGI format {format}; only BC1-BC3 are supported"
            ))),
            None => Err(ImageError::Decode("missing DDS DXGI format".into())),
        },
        other => Err(ImageError::Unsupported(format!(
            "unsupported DDS FourCC {other:?}; only DXT1/DXT3/DXT5 and DX10 BC1-BC3 are supported"
        ))),
    }
}

pub(crate) fn decode(bytes: &[u8], limits: DecodeLimits) -> Result<DecodedImage, ImageError> {
    let fields = parse_fields(bytes)?;
    let _variant = classify(&fields)?;
    if fields.flags & DDSD_REQUIRED_FLAGS != DDSD_REQUIRED_FLAGS {
        return Err(ImageError::Decode(format!(
            "invalid DDS header flags 0x{:08X}",
            fields.flags
        )));
    }
    crate::check_dimensions_with(fields.width, fields.height, limits)?;
    let linear_size = u64::from(fields.width).saturating_mul(u64::from(fields.height));
    crate::check_memory_with(fields.width, fields.height, linear_size, limits)?;
    decode_with_image_format(bytes, FormatKind::Dds, ImageFormat::Dds, limits)
}

pub(crate) fn probe_header(bytes: &[u8]) -> HeaderInfo {
    let Ok(fields) = parse_fields(bytes) else {
        return HeaderInfo::default();
    };
    let mut info = HeaderInfo::with_dims(fields.width, fields.height);
    info.pixel_format = classify(&fields).ok().map(str::to_owned);
    info
}
