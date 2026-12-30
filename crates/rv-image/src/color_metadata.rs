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
            gain_map: None,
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

/// Parsed PNG IHDR fields needed for pre-decode dimension/memory checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PngHeader {
    pub width: u32,
    pub height: u32,
    pub bit_depth: u8,
    pub color_type: u8,
}

impl PngHeader {
    /// Conservative native decode buffer bytes per pixel before image-crate conversion.
    pub(crate) fn native_bytes_per_pixel(self) -> u64 {
        let channels: u64 = match self.color_type {
            0 | 3 => 1,
            2 => 3,
            4 => 2,
            6 => 4,
            _ => 4,
        };
        let bytes_per_channel = if self.bit_depth > 8 { 2 } else { 1 };
        // Sub-byte grayscale/palette expands to at least one byte per channel; palette
        // expands to RGBA8. Clamp to at least 4 B/px for a conservative precheck.
        if self.color_type == 3 || self.bit_depth < 8 {
            4
        } else {
            channels.saturating_mul(bytes_per_channel).max(4)
        }
    }

    /// Whether 16-bit samples will be linearized into Rgba16F by the built-in pipeline.
    pub(crate) fn is_sixteen_bit(self) -> bool {
        self.bit_depth == 16
    }
}

/// Result of bounded PNG iCCP inspection/extraction before the image-crate decoder runs.
#[derive(Debug, Clone, Default)]
pub(crate) struct PngIccPreflight {
    /// Valid-size ICC bytes inflated under the 4 MiB cap, if a valid iCCP chunk was found.
    pub icc: Option<Vec<u8>>,
    /// PNG stream with every iCCP chunk removed so the main decoder never inflates ICC.
    pub sanitized: Option<Vec<u8>>,
    /// Warning for oversized/malformed iCCP chunks (fallback to sRGB, never fatal).
    pub warning: Option<String>,
}

fn png_chunk_at(bytes: &[u8], pos: usize) -> Option<(usize, &[u8], usize)> {
    let length = be_u32(bytes, pos)? as usize;
    let data_start = pos.checked_add(8)?;
    let data_end = data_start.checked_add(length)?;
    let next = data_end.checked_add(4)?;
    if next > bytes.len() {
        return None;
    }
    Some((pos, &bytes[data_start..data_end], next))
}

/// Parse PNG dimensions/sample layout from IHDR without inflating any ancillary chunks.
pub(crate) fn parse_png_header(bytes: &[u8]) -> Option<PngHeader> {
    if !bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        return None;
    }
    let (pos, data, _) = png_chunk_at(bytes, 8)?;
    if &bytes[pos + 4..pos + 8] != b"IHDR" || data.len() < 13 {
        return None;
    }
    let width = be_u32(data, 0)?;
    let height = be_u32(data, 4)?;
    if width == 0 || height == 0 {
        return None;
    }
    Some(PngHeader {
        width,
        height,
        bit_depth: data[8],
        color_type: data[9],
    })
}

/// Inflate an iCCP chunk payload with the strict 4 MiB output cap.
fn inflate_png_icc_chunk(data: &[u8]) -> Result<Vec<u8>, String> {
    // iCCP payload: 1..79-byte profile name, NUL terminator, compression method (0 = zlib).
    let Some(name_end) = data.iter().position(|&byte| byte == 0) else {
        return Err("PNG iCCP profile name is unterminated".to_owned());
    };
    if name_end == 0 || name_end > 79 {
        return Err("PNG iCCP profile name length is invalid".to_owned());
    }
    let Some(&method) = data.get(name_end + 1) else {
        return Err("PNG iCCP chunk is missing compression method".to_owned());
    };
    if method != 0 {
        return Err(format!("unsupported PNG iCCP compression method {method}"));
    }
    let compressed = &data[name_end + 2..];
    if compressed.is_empty() {
        return Err("PNG iCCP chunk has no compressed profile data".to_owned());
    }
    let inflated = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(
        compressed,
        MAX_ICC_PROFILE_BYTES,
    )
    .map_err(|error| {
        format!(
            "PNG iCCP profile exceeds the {MAX_ICC_PROFILE_BYTES}-byte cap or is malformed: {error}"
        )
    })?;
    if inflated.len() > MAX_ICC_PROFILE_BYTES {
        return Err(format!(
            "PNG iCCP profile exceeds the {MAX_ICC_PROFILE_BYTES}-byte cap"
        ));
    }
    Ok(inflated)
}

/// Inspect PNG chunks: inflate iCCP at most 4 MiB and strip it for the decoder.
///
/// Once an iCCP chunk has been seen the original stream is never returned unchanged:
/// scanning stops at IEND or a malformed/truncated tail while preserving the accumulated
/// ICC/warning, and `sanitized` keeps the iCCP-free prefix plus the remaining original tail
/// so the decoder can still diagnose/drop trailing damage without seeing any iCCP payload.
pub(crate) fn extract_png_icc_chunk(bytes: &[u8]) -> PngIccPreflight {
    let mut result = PngIccPreflight::default();
    if !bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        return result;
    }
    let mut pos = 8usize;
    let mut out: Option<Vec<u8>> = None;
    while pos < bytes.len() {
        if pos.saturating_add(8) > bytes.len() {
            if let Some(sanitized) = out.as_mut() {
                sanitized.extend_from_slice(&bytes[pos..]);
            }
            break;
        }
        let Some(length) = be_u32(bytes, pos).map(|value| value as usize) else {
            if let Some(sanitized) = out.as_mut() {
                sanitized.extend_from_slice(&bytes[pos..]);
            }
            break;
        };
        let kind = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let chunk_end = data_start
            .checked_add(length)
            .and_then(|end| end.checked_add(4));
        let complete = chunk_end.filter(|&end| end <= bytes.len());
        if kind == b"iCCP" && out.is_none() {
            let mut copy = Vec::with_capacity(bytes.len());
            copy.extend_from_slice(&bytes[..pos]);
            out = Some(copy);
        }
        let Some(next) = complete else {
            if let Some(sanitized) = out.as_mut() {
                if kind == b"iCCP" {
                    if result.icc.is_none() && result.warning.is_none() {
                        result.warning = Some(format!(
                            "PNG iCCP chunk is truncated (declared length {length} bytes)"
                        ));
                    }
                } else {
                    sanitized.extend_from_slice(&bytes[pos..]);
                }
            }
            break;
        };
        if kind == b"IEND" {
            if let Some(sanitized) = out.as_mut() {
                sanitized.extend_from_slice(&bytes[pos..]);
            }
            break;
        }
        if kind == b"iCCP" {
            if result.icc.is_none() && result.warning.is_none() {
                match inflate_png_icc_chunk(&bytes[data_start..next - 4]) {
                    Ok(profile) => result.icc = Some(profile),
                    Err(warning) => {
                        result.warning = Some(warning);
                        result.icc = None;
                    }
                }
            }
        } else if let Some(sanitized) = out.as_mut() {
            sanitized.extend_from_slice(&bytes[pos..next]);
        }
        pos = next;
    }
    result.sanitized = out;
    result
}

/// Bounded JPEG APP2 ICC_PROFILE assembler. Validates the 4 MiB cap across all chunks
/// before allocating the output, avoiding the image-crate decoder's post-allocation clone.
pub(crate) fn jpeg_icc_profile(bytes: &[u8]) -> Result<Option<Vec<u8>>, String> {
    const HEADER: &[u8] = b"ICC_PROFILE\0";
    if bytes.get(..2) != Some(&[0xff, 0xd8][..]) {
        return Ok(None);
    }
    let mut chunks: [Option<&[u8]>; 255] = [None; 255];
    let mut expected_count: Option<u8> = None;
    let mut total = 0usize;
    let mut pos = 2usize;
    while pos < bytes.len() {
        if bytes[pos] != 0xff {
            break;
        }
        while pos < bytes.len() && bytes[pos] == 0xff {
            pos += 1;
        }
        let Some(&marker) = bytes.get(pos) else {
            break;
        };
        pos += 1;
        match marker {
            0xd8 | 0x01 | 0xd0..=0xd7 => continue,
            0xd9 | 0xda => break,
            0x00 => break,
            _ => {}
        }
        let Some(length_bytes) = bytes.get(pos..pos + 2) else {
            break;
        };
        let segment_len = usize::from(u16::from_be_bytes([length_bytes[0], length_bytes[1]]));
        if segment_len < 2 {
            break;
        }
        let Some(end) = pos.checked_add(segment_len) else {
            break;
        };
        if end > bytes.len() {
            break;
        }
        let data = &bytes[pos + 2..end];
        if marker == 0xe2 && data.len() > HEADER.len() + 2 && data.starts_with(HEADER) {
            let seq = data[HEADER.len()];
            let count = data[HEADER.len() + 1];
            if seq == 0 || count == 0 || seq > count {
                return Err("malformed JPEG ICC_PROFILE chunk sequence".to_owned());
            }
            if let Some(existing_count) = expected_count {
                if existing_count != count {
                    return Err("inconsistent JPEG ICC_PROFILE chunk counts".to_owned());
                }
            } else {
                expected_count = Some(count);
            }
            let payload = &data[HEADER.len() + 2..];
            let slot = &mut chunks[usize::from(seq - 1)];
            if let Some(existing) = *slot {
                if existing != payload {
                    return Err("conflicting duplicate JPEG ICC_PROFILE chunks".to_owned());
                }
            } else {
                total = total.saturating_add(payload.len());
                if total > MAX_ICC_PROFILE_BYTES {
                    return Err(format!(
                        "JPEG ICC profile exceeds the {MAX_ICC_PROFILE_BYTES}-byte cap"
                    ));
                }
                *slot = Some(payload);
            }
        }
        pos = end;
    }
    let Some(count) = expected_count else {
        return Ok(None);
    };
    let count = usize::from(count);
    let mut profile = Vec::new();
    profile
        .try_reserve_exact(total)
        .map_err(|_| "JPEG ICC profile allocation failed".to_owned())?;
    for slot in &chunks[..count] {
        let Some(chunk) = slot else {
            return Err("JPEG ICC_PROFILE chunks are incomplete".to_owned());
        };
        profile.extend_from_slice(chunk);
    }
    Ok(Some(profile))
}

/// Bounded WebP RIFF ICCP extractor; rejects oversized chunks before copying.
pub(crate) fn webp_icc_profile(bytes: &[u8]) -> Result<Option<Vec<u8>>, String> {
    if bytes.len() < 12 || bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WEBP") {
        return Ok(None);
    }
    let mut pos = 12usize;
    while pos.saturating_add(8) <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let data_start = pos + 8;
        let Some(end) = data_start.checked_add(size) else {
            break;
        };
        if end > bytes.len() {
            break;
        }
        if id == b"ICCP" {
            if size > MAX_ICC_PROFILE_BYTES {
                return Err(format!(
                    "WebP ICC profile exceeds the {MAX_ICC_PROFILE_BYTES}-byte cap"
                ));
            }
            let mut profile = Vec::new();
            profile
                .try_reserve_exact(size)
                .map_err(|_| "WebP ICC profile allocation failed".to_owned())?;
            profile.extend_from_slice(&bytes[data_start..end]);
            return Ok(Some(profile));
        }
        let padded = end.saturating_add(size & 1);
        if padded > bytes.len() {
            break;
        }
        pos = padded;
    }
    Ok(None)
}

fn skip_gif_subblocks(bytes: &[u8], pos: &mut usize) -> bool {
    loop {
        let Some(&size) = bytes.get(*pos) else {
            return false;
        };
        *pos += 1;
        if size == 0 {
            return true;
        }
        let Some(end) = pos.checked_add(usize::from(size)) else {
            return false;
        };
        if end > bytes.len() {
            return false;
        }
        *pos = end;
    }
}

/// Bounded GIF ICCRGBG1012 application-extension extractor.
pub(crate) fn gif_icc_profile(bytes: &[u8]) -> Result<Option<Vec<u8>>, String> {
    if bytes.len() < 13 || !(bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        return Ok(None);
    }
    let mut pos = 13usize;
    if bytes[10] & 0x80 != 0 {
        let entries = 1usize << (usize::from(bytes[10] & 0x07) + 1);
        pos = pos.saturating_add(entries.saturating_mul(3));
    }
    while pos < bytes.len() {
        match bytes[pos] {
            0x3b => break,
            0x21 => {
                let Some(&label) = bytes.get(pos + 1) else {
                    break;
                };
                pos += 2;
                if label == 0xff {
                    let Some(&block_size) = bytes.get(pos) else {
                        break;
                    };
                    pos += 1;
                    let Some(ident_end) = pos.checked_add(usize::from(block_size)) else {
                        break;
                    };
                    if ident_end > bytes.len() {
                        break;
                    }
                    let ident = &bytes[pos..ident_end];
                    if block_size == 11 && ident == b"ICCRGBG1012" {
                        let mut scan = ident_end;
                        let mut total = 0usize;
                        loop {
                            let Some(&size) = bytes.get(scan) else {
                                return Err("GIF ICC profile data is truncated".to_owned());
                            };
                            scan += 1;
                            if size == 0 {
                                break;
                            }
                            let Some(next) = scan.checked_add(usize::from(size)) else {
                                return Err("GIF ICC profile data is malformed".to_owned());
                            };
                            if next > bytes.len() {
                                return Err("GIF ICC profile data is truncated".to_owned());
                            }
                            total = total.saturating_add(usize::from(size));
                            if total > MAX_ICC_PROFILE_BYTES {
                                return Err(format!(
                                    "GIF ICC profile exceeds the {MAX_ICC_PROFILE_BYTES}-byte cap"
                                ));
                            }
                            scan = next;
                        }
                        let mut profile = Vec::new();
                        profile
                            .try_reserve_exact(total)
                            .map_err(|_| "GIF ICC profile allocation failed".to_owned())?;
                        let mut copy_pos = ident_end;
                        loop {
                            let size = usize::from(bytes[copy_pos]);
                            copy_pos += 1;
                            if size == 0 {
                                break;
                            }
                            profile.extend_from_slice(&bytes[copy_pos..copy_pos + size]);
                            copy_pos += size;
                        }
                        return Ok(Some(profile));
                    }
                    pos = ident_end;
                    if !skip_gif_subblocks(bytes, &mut pos) {
                        break;
                    }
                } else if !skip_gif_subblocks(bytes, &mut pos) {
                    break;
                }
            }
            0x2c | 0x00 => break,
            _ => break,
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg_with_icc_chunks(count: u8, payload_len: usize) -> Vec<u8> {
        let mut out = vec![0xff, 0xd8];
        for seq in 1..=count {
            let data_len = 14 + payload_len;
            let seg_len = u16::try_from(data_len + 2).expect("segment length fits JPEG");
            out.extend_from_slice(&[0xff, 0xe2]);
            out.extend_from_slice(&seg_len.to_be_bytes());
            out.extend_from_slice(b"ICC_PROFILE\0");
            out.push(seq);
            out.push(count);
            out.resize(out.len() + payload_len, 0);
        }
        out.extend_from_slice(&[0xff, 0xd9]);
        out
    }

    #[test]
    fn jpeg_webp_gif_icc_parsers_reject_oversized_profiles_before_copy() {
        let max = MAX_ICC_PROFILE_BYTES;

        let jpeg = jpeg_with_icc_chunks(65, 65_500);
        let err = jpeg_icc_profile(&jpeg).expect_err("65 x 65_500-byte chunks exceed 4 MiB");
        assert!(err.contains("exceeds"), "{err}");
        let small = jpeg_with_icc_chunks(2, 32);
        let parsed = jpeg_icc_profile(&small)
            .expect("bounded chunk sequence parses")
            .expect("profile present");
        assert_eq!(parsed.len(), 64);

        let mut webp = b"RIFF".to_vec();
        webp.extend_from_slice(&0u32.to_le_bytes());
        webp.extend_from_slice(b"WEBPICCP");
        webp.extend_from_slice(&u32::try_from(max + 1).expect("u32").to_le_bytes());
        webp.resize(webp.len() + max + 1, 0);
        let err = webp_icc_profile(&webp).expect_err("oversized WebP ICCP must be capped");
        assert!(err.contains("exceeds"), "{err}");

        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&[1, 0, 1, 0, 0, 0, 0]);
        gif.extend_from_slice(&[0x21, 0xff, 0x0b]);
        gif.extend_from_slice(b"ICCRGBG1012");
        let mut remaining = max + 1;
        while remaining > 0 {
            let block = remaining.min(255);
            gif.push(block as u8);
            gif.resize(gif.len() + block, 0);
            remaining -= block;
        }
        gif.push(0);
        gif.push(0x3b);
        let err = gif_icc_profile(&gif).expect_err("oversized GIF ICC must be capped");
        assert!(err.contains("exceeds"), "{err}");
    }
}
