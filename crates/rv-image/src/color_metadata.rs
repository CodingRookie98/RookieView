// SPDX-License-Identifier: GPL-3.0-only
//! Bounded container color-metadata parsers (PNG cICP/cLLI/mDCV, AVIF colr/clli/mdcv, TIFF ICC).

use rv_core::{ColorInfo, ColorPrimaries, HdrMetadata, MAX_ICC_PROFILE_BYTES, TransferFunction};

/// A parsed CICP (Coding Independent Code Points) tuple from PNG cICP or AVIF nclx.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CicpFields {
    pub primaries: u8,
    pub transfer: u8,
    pub matrix: u8,
    pub full_range: bool,
}

impl CicpFields {
    /// ColorInfo for an SDR/HDR CICP-coded source (no ICC profile attached).
    pub fn color_info(self) -> ColorInfo {
        let raw_primaries = map_cicp_primaries(self.primaries);
        let raw_transfer = map_cicp_transfer(self.transfer);
        let primaries = if raw_primaries == ColorPrimaries::Unknown {
            ColorPrimaries::Bt709
        } else {
            raw_primaries
        };
        let transfer = if raw_transfer == TransferFunction::Unknown {
            TransferFunction::Srgb
        } else {
            raw_transfer
        };
        ColorInfo {
            primaries,
            transfer,
            is_hdr: matches!(raw_transfer, TransferFunction::Pq | TransferFunction::Hlg),
            hdr_metadata: None,
            icc_profile: None,
            icc_description: None,
        }
    }
}

pub fn map_cicp_primaries(code: u8) -> ColorPrimaries {
    match code {
        1 | 5 | 6 | 7 => ColorPrimaries::Bt709,
        9 => ColorPrimaries::Bt2020,
        11 => ColorPrimaries::DciP3,
        12 => ColorPrimaries::DisplayP3,
        _ => ColorPrimaries::Unknown,
    }
}

pub fn map_cicp_transfer(code: u8) -> TransferFunction {
    match code {
        1 | 6 | 13 | 14 | 15 => TransferFunction::Srgb,
        8 => TransferFunction::Linear,
        16 => TransferFunction::Pq,
        18 => TransferFunction::Hlg,
        _ => TransferFunction::Unknown,
    }
}

/// Color metadata parsed from PNG cICP/cLLI/mDCV chunks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PngColorMetadata {
    pub cicp: Option<CicpFields>,
    pub hdr: HdrMetadata,
}

/// Color metadata parsed from AVIF colr/clli/mdcv boxes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AvifColorMetadata {
    pub icc_profile: Option<Vec<u8>>,
    pub nclx: Option<CicpFields>,
    pub hdr: HdrMetadata,
}

fn be_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

fn be_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn be_u64(bytes: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from_be_bytes(
        bytes.get(offset..offset + 8)?.try_into().ok()?,
    ))
}

fn units_1e4_to_cd_m2(raw: u32) -> u32 {
    u32::try_from((u64::from(raw) + 5_000) / 10_000).unwrap_or(u32::MAX)
}

/// Parse PNG cICP/cLLI/mDCV chunks. Never allocates from chunk lengths and stops cleanly on
/// truncated/malformed chunk streams.
pub fn parse_png_color_metadata(bytes: &[u8]) -> PngColorMetadata {
    let mut out = PngColorMetadata::default();
    if !bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        return out;
    }
    let mut pos = 8usize;
    while pos.saturating_add(12) <= bytes.len() {
        let Some(length) = be_u32(bytes, pos).map(|v| v as usize) else {
            break;
        };
        let Some(data_start) = pos.checked_add(8) else {
            break;
        };
        let Some(data_end) = data_start.checked_add(length) else {
            break;
        };
        let Some(next) = data_end.checked_add(4) else {
            break;
        };
        if next > bytes.len() {
            break;
        }
        let kind = &bytes[pos + 4..data_start];
        let data = &bytes[data_start..data_end];
        match kind {
            b"cICP" if data.len() >= 4 => {
                if out.cicp.is_none() {
                    out.cicp = Some(CicpFields {
                        primaries: data[0],
                        transfer: data[1],
                        matrix: data[2],
                        // PNG cICP stores the full-range flag as a single byte 0 or 1.
                        full_range: data[3] != 0,
                    });
                }
            }
            b"cLLI" if data.len() >= 8 => {
                if let (Some(max_cll), Some(max_fall)) = (be_u32(data, 0), be_u32(data, 4)) {
                    if out.hdr.max_cll.is_none() {
                        out.hdr.max_cll = Some(units_1e4_to_cd_m2(max_cll));
                    }
                    if out.hdr.max_fall.is_none() {
                        out.hdr.max_fall = Some(units_1e4_to_cd_m2(max_fall));
                    }
                }
            }
            b"mDCV" if data.len() >= 24 => {
                if let (Some(max_lum), Some(min_lum)) = (be_u32(data, 16), be_u32(data, 20)) {
                    if out.hdr.mastering_max_luminance.is_none() {
                        out.hdr.mastering_max_luminance = Some(units_1e4_to_cd_m2(max_lum));
                    }
                    if out.hdr.mastering_min_luminance.is_none() {
                        out.hdr.mastering_min_luminance = Some(min_lum);
                    }
                }
            }
            b"IEND" => break,
            _ => {}
        }
        pos = next;
    }
    out
}

fn parse_avif_colr(data: &[u8], out: &mut AvifColorMetadata) {
    if data.len() < 7 {
        return;
    }
    match &data[..4] {
        b"nclx" => {
            // ISO/IEC 23000-22 nclx: three big-endian u16 code points plus a full-range byte.
            if out.nclx.is_none() && data.len() >= 11 {
                let (Some(primaries), Some(transfer), Some(matrix)) =
                    (be_u16(data, 4), be_u16(data, 6), be_u16(data, 8))
                else {
                    return;
                };
                out.nclx = Some(CicpFields {
                    primaries: u8::try_from(primaries).unwrap_or(0),
                    transfer: u8::try_from(transfer).unwrap_or(0),
                    matrix: u8::try_from(matrix).unwrap_or(0),
                    full_range: data[10] & 0x80 != 0,
                });
            }
        }
        b"rICC" | b"prof" => {
            let icc = &data[4..];
            if out.icc_profile.is_none() && icc.len() <= MAX_ICC_PROFILE_BYTES {
                out.icc_profile = Some(icc.to_vec());
            }
        }
        _ => {}
    }
}

fn parse_avif_clli(data: &[u8], out: &mut AvifColorMetadata) {
    if data.len() < 4 {
        return;
    }
    if let (Some(max_cll), Some(max_fall)) = (be_u16(data, 0), be_u16(data, 2)) {
        if out.hdr.max_cll.is_none() {
            out.hdr.max_cll = Some(u32::from(max_cll));
        }
        if out.hdr.max_fall.is_none() {
            out.hdr.max_fall = Some(u32::from(max_fall));
        }
    }
}

fn parse_avif_mdcv(data: &[u8], out: &mut AvifColorMetadata) {
    if data.len() < 24 {
        return;
    }
    if let (Some(max_lum), Some(min_lum)) = (be_u32(data, 16), be_u32(data, 20)) {
        if out.hdr.mastering_max_luminance.is_none() {
            out.hdr.mastering_max_luminance = Some(units_1e4_to_cd_m2(max_lum));
        }
        if out.hdr.mastering_min_luminance.is_none() {
            out.hdr.mastering_min_luminance = Some(min_lum);
        }
    }
}

fn tiff_u16(bytes: &[u8], offset: usize, little_endian: bool) -> Option<u16> {
    let raw: [u8; 2] = bytes.get(offset..offset + 2)?.try_into().ok()?;
    Some(if little_endian {
        u16::from_le_bytes(raw)
    } else {
        u16::from_be_bytes(raw)
    })
}

fn tiff_u32(bytes: &[u8], offset: usize, little_endian: bool) -> Option<u32> {
    let raw: [u8; 4] = bytes.get(offset..offset + 4)?.try_into().ok()?;
    Some(if little_endian {
        u32::from_le_bytes(raw)
    } else {
        u32::from_be_bytes(raw)
    })
}

/// Extract the TIFF InterColorProfile tag (34675) with byte-order/type bounds checks.
/// Works around image/tiff 0.11's decoder returning None for UNDEFINED-typed ICC fields.
pub fn tiff_icc_profile(bytes: &[u8]) -> Option<Vec<u8>> {
    let little_endian = match bytes.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    if tiff_u16(bytes, 2, little_endian)? != 42 {
        return None;
    }
    let ifd_offset = usize::try_from(tiff_u32(bytes, 4, little_endian)?).ok()?;
    let count = usize::from(tiff_u16(bytes, ifd_offset, little_endian)?);
    let entries_start = ifd_offset.checked_add(2)?;
    let entries_bytes = count.checked_mul(12)?;
    let entries_end = entries_start.checked_add(entries_bytes)?;
    if entries_end > bytes.len() {
        return None;
    }
    for index in 0..count {
        let entry = entries_start.checked_add(index.checked_mul(12)?)?;
        if tiff_u16(bytes, entry, little_endian)? != 34675 {
            continue;
        }
        let field_type = tiff_u16(bytes, entry + 2, little_endian)?;
        if !matches!(field_type, 1 | 7) {
            return None;
        }
        let length = usize::try_from(tiff_u32(bytes, entry + 4, little_endian)?).ok()?;
        if length == 0 || length > MAX_ICC_PROFILE_BYTES {
            return None;
        }
        let data_offset = if length <= 4 {
            entry + 8
        } else {
            usize::try_from(tiff_u32(bytes, entry + 8, little_endian)?).ok()?
        };
        let end = data_offset.checked_add(length)?;
        return bytes.get(data_offset..end).map(<[u8]>::to_vec);
    }
    None
}

/// Parse AVIF/HEIF ISOBMFF boxes for colr (rICC/prof/nclx), clli, and mdcv metadata.
pub fn parse_avif_color_metadata(bytes: &[u8]) -> AvifColorMetadata {
    let mut out = AvifColorMetadata::default();
    scan_avif_boxes(bytes, 0, bytes.len(), 0, &mut out);
    out
}

fn scan_avif_boxes(bytes: &[u8], start: usize, end: usize, depth: u8, out: &mut AvifColorMetadata) {
    if depth > 10 || start >= end {
        return;
    }
    let mut pos = start;
    while pos.saturating_add(8) <= end {
        let Some(size32) = be_u32(bytes, pos) else {
            break;
        };
        let Some(kind_slice) = bytes.get(pos + 4..pos + 8) else {
            break;
        };
        let kind = [kind_slice[0], kind_slice[1], kind_slice[2], kind_slice[3]];
        let (size, header_len) = if size32 == 1 {
            let Some(size64) = be_u64(bytes, pos + 8) else {
                break;
            };
            let Ok(size) = usize::try_from(size64) else {
                break;
            };
            (size, 16usize)
        } else if size32 == 0 {
            (end - pos, 8usize)
        } else {
            (size32 as usize, 8usize)
        };
        if size < header_len {
            break;
        }
        let Some(box_end) = pos.checked_add(size) else {
            break;
        };
        if box_end > end {
            break;
        }
        let payload = pos + header_len;
        match &kind {
            b"meta" => {
                if payload + 4 <= box_end {
                    scan_avif_boxes(bytes, payload + 4, box_end, depth + 1, out);
                }
            }
            b"iprp" | b"ipco" | b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" => {
                scan_avif_boxes(bytes, payload, box_end, depth + 1, out);
            }
            b"colr" => parse_avif_colr(&bytes[payload..box_end], out),
            b"clli" => parse_avif_clli(&bytes[payload..box_end], out),
            b"mdcv" => parse_avif_mdcv(&bytes[payload..box_end], out),
            _ => {}
        }
        pos = box_end;
    }
}
