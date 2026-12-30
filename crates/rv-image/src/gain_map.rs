// SPDX-License-Identifier: GPL-3.0-only
//! Bounded pure-Rust Ultra HDR JPEG (`hdrgm:*` + MPF) and ISO/TS 21496-1 Gain Map prober.
//!
//! This module is strictly probe-only for `v0.5.0`: it never alters decoded pixels, never
//! allocates from untrusted lengths, caps XMP scanning to [`MAX_XMP_BYTES`], rejects nested
//! MPF segments, and isolates panics behind `catch_unwind`.

use std::panic::{AssertUnwindSafe, catch_unwind};

use rv_core::{GainMapInfo, GainMapStandard};

const JPEG_SOI: [u8; 2] = [0xff, 0xd8];
const XMP_APP1_HEADER: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const ISO21496_APP2_URN: &[u8] = b"urn:iso:std:iso:ts:21496:-1\0";
const MPF_APP2_HEADER: &[u8] = b"MPF\0";

/// Maximum cumulative APP1 XMP bytes inspected per JPEG image (256 KiB).
pub const MAX_XMP_BYTES: usize = 256 * 1024;
const MAX_MPF_IFD_ENTRIES: usize = 64;
const MAX_MPF_IMAGES: usize = 16;

#[derive(Debug, Clone, Copy, Default)]
struct ParsedFields {
    is_multichannel: bool,
    gain_map_max_stops: Option<f32>,
    hdr_capacity_min: Option<f32>,
    hdr_capacity_max: Option<f32>,
    base_rendition_is_hdr: Option<bool>,
}

impl ParsedFields {
    fn merge_missing_from(&mut self, fallback: Self) {
        if self.gain_map_max_stops.is_none() {
            self.gain_map_max_stops = fallback.gain_map_max_stops;
        }
        if self.hdr_capacity_min.is_none() {
            self.hdr_capacity_min = fallback.hdr_capacity_min;
        }
        if self.hdr_capacity_max.is_none() {
            self.hdr_capacity_max = fallback.hdr_capacity_max;
        }
        if self.base_rendition_is_hdr.is_none() {
            self.base_rendition_is_hdr = fallback.base_rendition_is_hdr;
        }
        if !self.is_multichannel {
            self.is_multichannel = fallback.is_multichannel;
        }
    }
}

#[derive(Debug, Default)]
struct HeadScan {
    iso_seen: bool,
    iso_full: Option<ParsedFields>,
    xmp_seen: bool,
    xmp_fields: Option<ParsedFields>,
    mpf_segments: Vec<(usize, usize)>,
    saw_mpf: bool,
}

#[derive(Debug, Clone, Copy)]
struct SecondaryRange {
    start: usize,
    end: usize,
}

/// Probe a JPEG byte slice for Ultra HDR XMP (`hdrgm:*`) / ISO/TS 21496-1 Gain Map metadata.
///
/// Returns `None` for non-JPEGs, ordinary SDR JPEGs, or malformed/hostile containers without
/// affecting main image decoding.
pub fn probe_jpeg_gain_map(bytes: &[u8]) -> Option<GainMapInfo> {
    if bytes.len() < 4 || bytes[..2] != JPEG_SOI {
        return None;
    }
    catch_unwind(AssertUnwindSafe(|| probe_jpeg_gain_map_inner(bytes)))
        .ok()
        .flatten()
}

fn probe_jpeg_gain_map_inner(bytes: &[u8]) -> Option<GainMapInfo> {
    let primary = scan_jpeg_head(bytes, true);
    let mut iso_seen = primary.iso_seen;
    let mut iso_full = primary.iso_full;
    let mut xmp_seen = primary.xmp_seen;
    let mut xmp_fields = primary.xmp_fields;
    let mut has_mpf_secondary = false;

    if !primary.mpf_segments.is_empty()
        && let Some(primary_eoi) = find_primary_eoi(bytes)
    {
        let mut ranges = Vec::new();
        for &(seg_start, seg_end) in &primary.mpf_segments {
            if let Some(payload) = bytes.get(seg_start..seg_end) {
                parse_mpf_secondary_ranges(payload, seg_start, primary_eoi, bytes, &mut ranges);
            }
        }
        for range in ranges {
            let Some(secondary_bytes) = bytes.get(range.start..range.end) else {
                continue;
            };
            let secondary = scan_jpeg_head(secondary_bytes, false);
            if secondary.saw_mpf {
                log::warn!("rejecting nested MPF inside secondary JPEG gain map candidate");
                continue;
            }
            has_mpf_secondary = true;
            if secondary.iso_seen {
                iso_seen = true;
                if let Some(fields) = secondary.iso_full {
                    iso_full = Some(fields);
                }
            }
            if secondary.xmp_seen {
                xmp_seen = true;
                xmp_fields = Some(match (xmp_fields, secondary.xmp_fields) {
                    (Some(base), Some(mut sec)) => {
                        sec.merge_missing_from(base);
                        sec
                    }
                    (None, Some(sec)) => sec,
                    (Some(base), None) => base,
                    (None, None) => ParsedFields::default(),
                });
            }
            // Prefer stopping once we found the actual gain map secondary image.
            if secondary.iso_full.is_some() || secondary.xmp_seen {
                break;
            }
        }
    }

    let standard = match (iso_seen, xmp_seen) {
        (true, true) => GainMapStandard::Both,
        (true, false) => GainMapStandard::Iso21496_1,
        (false, true) => GainMapStandard::UltraHdrXmp,
        (false, false) => return None,
    };

    let merged = match standard {
        GainMapStandard::Iso21496_1 => iso_full.unwrap_or_default(),
        GainMapStandard::UltraHdrXmp => xmp_fields.unwrap_or_default(),
        GainMapStandard::Both => {
            let mut fields = iso_full.unwrap_or_default();
            if let Some(xmp) = xmp_fields {
                if iso_full.is_none() {
                    fields = xmp;
                } else {
                    if fields.gain_map_max_stops.is_none() {
                        fields.gain_map_max_stops = xmp.gain_map_max_stops;
                    }
                    if fields.hdr_capacity_min.is_none() {
                        fields.hdr_capacity_min = xmp.hdr_capacity_min;
                    }
                    if fields.hdr_capacity_max.is_none() {
                        fields.hdr_capacity_max = xmp.hdr_capacity_max;
                    }
                    if fields.base_rendition_is_hdr.is_none() {
                        fields.base_rendition_is_hdr = xmp.base_rendition_is_hdr;
                    }
                }
            }
            fields
        }
    };

    Some(GainMapInfo {
        standard,
        is_multichannel: merged.is_multichannel,
        gain_map_max_stops: merged.gain_map_max_stops.filter(|v| v.is_finite()),
        hdr_capacity_min: merged.hdr_capacity_min.filter(|v| v.is_finite()),
        hdr_capacity_max: merged.hdr_capacity_max.filter(|v| v.is_finite()),
        base_rendition_is_hdr: merged.base_rendition_is_hdr.unwrap_or(false),
        has_mpf_secondary,
    })
}

fn scan_jpeg_head(bytes: &[u8], collect_mpf: bool) -> HeadScan {
    let mut scan = HeadScan::default();
    if bytes.len() < 4 || bytes[..2] != JPEG_SOI {
        return scan;
    }
    let mut pos = 2usize;
    let mut xmp_budget = MAX_XMP_BYTES;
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
            0xda | 0xd9 | 0x00 => break,
            _ => {}
        }
        let Some(len) = be_u16(bytes, pos).map(usize::from) else {
            break;
        };
        if len < 2 {
            break;
        }
        let Some(end) = pos.checked_add(len) else {
            break;
        };
        if end > bytes.len() {
            break;
        }
        let data_start = pos + 2;
        let data = &bytes[data_start..end];
        match marker {
            0xe1 if data.starts_with(XMP_APP1_HEADER) && xmp_budget > 0 => {
                let raw_xmp = &data[XMP_APP1_HEADER.len()..];
                let capped_len = raw_xmp.len().min(xmp_budget);
                xmp_budget = xmp_budget.saturating_sub(capped_len);
                let xmp_slice = &raw_xmp[..capped_len];
                if let Some((seen, fields)) = parse_xmp_hdrgm(xmp_slice)
                    && seen
                {
                    scan.xmp_seen = true;
                    scan.xmp_fields = Some(match scan.xmp_fields {
                        Some(mut existing) => {
                            existing.merge_missing_from(fields);
                            existing
                        }
                        None => fields,
                    });
                }
            }
            0xe2 if data.starts_with(ISO21496_APP2_URN) => {
                let payload = &data[ISO21496_APP2_URN.len()..];
                match parse_iso21496_payload(payload) {
                    Some(IsoParsed::VersionOnly) => {
                        scan.iso_seen = true;
                    }
                    Some(IsoParsed::Full(fields)) => {
                        scan.iso_seen = true;
                        scan.iso_full = Some(fields);
                    }
                    None => {}
                }
            }
            0xe2 if data.starts_with(MPF_APP2_HEADER) => {
                scan.saw_mpf = true;
                if collect_mpf && scan.mpf_segments.len() < 4 {
                    scan.mpf_segments
                        .push((data_start + MPF_APP2_HEADER.len(), end));
                }
            }
            _ => {}
        }
        pos = end;
    }
    scan
}

/// Find byte offset immediately after the primary JPEG's EOI marker (`0xFF 0xD9`).
fn find_primary_eoi(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 4 || bytes[..2] != JPEG_SOI {
        return None;
    }
    let mut pos = 2usize;
    let mut seen_sos = false;
    while pos < bytes.len() {
        if seen_sos {
            while pos < bytes.len() {
                if bytes[pos] != 0xff {
                    pos += 1;
                    continue;
                }
                let next = *bytes.get(pos + 1)?;
                match next {
                    0x00 | 0xd0..=0xd7 => pos += 2,
                    0xff => pos += 1,
                    0xd9 => return pos.checked_add(2),
                    _ => break,
                }
            }
            if pos >= bytes.len() {
                return None;
            }
        }
        if bytes.get(pos) != Some(&0xff) {
            pos += 1;
            continue;
        }
        while pos < bytes.len() && bytes[pos] == 0xff {
            pos += 1;
        }
        let marker = *bytes.get(pos)?;
        pos += 1;
        match marker {
            0x00 | 0x01 | 0xd0..=0xd8 => continue,
            0xd9 => return if seen_sos { pos.checked_add(0) } else { None },
            _ => {}
        }
        let len = usize::from(be_u16(bytes, pos)?);
        if len < 2 {
            return None;
        }
        let end = pos.checked_add(len)?;
        if end > bytes.len() {
            return None;
        }
        if marker == 0xda {
            seen_sos = true;
        }
        pos = end;
    }
    None
}

fn parse_mpf_secondary_ranges(
    tiff: &[u8],
    tiff_base: usize,
    primary_eoi: usize,
    full_bytes: &[u8],
    out: &mut Vec<SecondaryRange>,
) {
    let little_endian = match tiff.get(0..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return,
    };
    if tiff_u16(tiff, 2, little_endian) != Some(42) {
        return;
    }
    let Some(ifd_offset) = tiff_u32(tiff, 4, little_endian).and_then(|v| usize::try_from(v).ok())
    else {
        return;
    };
    let Some(entry_count) = tiff_u16(tiff, ifd_offset, little_endian).map(usize::from) else {
        return;
    };
    if entry_count == 0 || entry_count > MAX_MPF_IFD_ENTRIES {
        return;
    }
    let Some(entries_start) = ifd_offset.checked_add(2) else {
        return;
    };
    let Some(entries_bytes) = entry_count.checked_mul(12) else {
        return;
    };
    let Some(entries_end) = entries_start.checked_add(entries_bytes) else {
        return;
    };
    if entries_end > tiff.len() {
        return;
    }

    let mut num_images: Option<usize> = None;
    let mut mp_entry_slice: Option<&[u8]> = None;

    for idx in 0..entry_count {
        let Some(entry_off) = idx
            .checked_mul(12)
            .and_then(|d| entries_start.checked_add(d))
        else {
            return;
        };
        let Some(tag) = tiff_u16(tiff, entry_off, little_endian) else {
            return;
        };
        match tag {
            // NumberOfImages (LONG, count 1, inline value)
            0xb001 => {
                if let Some(count) = tiff_u32(tiff, entry_off + 4, little_endian)
                    && count == 1
                    && let Some(val) = tiff_u32(tiff, entry_off + 8, little_endian)
                        .and_then(|v| usize::try_from(v).ok())
                {
                    num_images = Some(val.min(MAX_MPF_IMAGES));
                }
            }
            // MPEntry (UNDEFINED, count = 16 * NumberOfImages)
            0xb002 => {
                let Some(byte_count) = tiff_u32(tiff, entry_off + 4, little_endian)
                    .and_then(|v| usize::try_from(v).ok())
                else {
                    continue;
                };
                if !(32..=MAX_MPF_IMAGES * 16).contains(&byte_count) {
                    continue;
                }
                let Some(data_off) = tiff_u32(tiff, entry_off + 8, little_endian)
                    .and_then(|v| usize::try_from(v).ok())
                else {
                    continue;
                };
                let Some(data_end) = data_off.checked_add(byte_count) else {
                    continue;
                };
                mp_entry_slice = tiff.get(data_off..data_end);
            }
            _ => {}
        }
    }

    let (Some(count), Some(entries)) = (num_images, mp_entry_slice) else {
        return;
    };
    if count < 2 {
        return;
    }
    let available = (entries.len() / 16).min(count);
    for idx in 1..available {
        let base = idx * 16;
        let Some(size) =
            tiff_u32(entries, base + 4, little_endian).and_then(|v| usize::try_from(v).ok())
        else {
            continue;
        };
        let Some(offset) =
            tiff_u32(entries, base + 8, little_endian).and_then(|v| usize::try_from(v).ok())
        else {
            continue;
        };
        if size < 4 {
            continue;
        }
        let Some(start) = tiff_base.checked_add(offset) else {
            continue;
        };
        let Some(end) = start.checked_add(size) else {
            continue;
        };
        // Secondary image must sit strictly at or after the primary EOI and within file bounds.
        if start < primary_eoi || end > full_bytes.len() {
            continue;
        }
        if full_bytes.get(start..start + 2) != Some(&JPEG_SOI[..]) {
            continue;
        }
        if out.len() < MAX_MPF_IMAGES {
            out.push(SecondaryRange { start, end });
        }
    }
}

enum IsoParsed {
    VersionOnly,
    Full(ParsedFields),
}

fn parse_iso21496_payload(payload: &[u8]) -> Option<IsoParsed> {
    if payload.len() < 4 {
        return None;
    }
    let min_version = be_u16(payload, 0)?;
    let _writer_version = be_u16(payload, 2)?;
    if min_version != 0 {
        return None;
    }
    if payload.len() == 4 {
        return Some(IsoParsed::VersionOnly);
    }
    let flags = *payload.get(4)?;
    let is_multichannel = (flags & 0x80) != 0;
    let channel_count = if is_multichannel { 3usize } else { 1usize };
    let required_len = 5usize
        .checked_add(16)?
        .checked_add(channel_count.checked_mul(40)?)?;
    if payload.len() < required_len {
        return None;
    }

    let base_hdr_headroom = be_u_rational(payload, 5)?;
    let alternate_hdr_headroom = be_u_rational(payload, 13)?;

    let mut gain_map_max: Option<f32> = None;
    for ch in 0..channel_count {
        let off = 21 + ch * 40;
        let _gm_min = be_s_rational(payload, off)?;
        let gm_max = be_s_rational(payload, off + 8)?;
        let gamma = be_u_rational(payload, off + 16)?;
        let _base_offset = be_s_rational(payload, off + 24)?;
        let _alt_offset = be_s_rational(payload, off + 32)?;
        if gamma <= 0.0 || !gamma.is_finite() {
            return None;
        }
        gain_map_max = Some(match gain_map_max {
            Some(prev) => prev.max(gm_max),
            None => gm_max,
        });
    }

    let base_rendition_is_hdr = base_hdr_headroom > alternate_hdr_headroom;
    let hdr_capacity_min = base_hdr_headroom.min(alternate_hdr_headroom);
    let hdr_capacity_max = base_hdr_headroom.max(alternate_hdr_headroom);

    Some(IsoParsed::Full(ParsedFields {
        is_multichannel,
        gain_map_max_stops: gain_map_max.filter(|v| v.is_finite()),
        hdr_capacity_min: Some(hdr_capacity_min).filter(|v| v.is_finite()),
        hdr_capacity_max: Some(hdr_capacity_max).filter(|v| v.is_finite()),
        base_rendition_is_hdr: Some(base_rendition_is_hdr),
    }))
}

fn parse_xmp_hdrgm(bytes: &[u8]) -> Option<(bool, ParsedFields)> {
    let text = std::str::from_utf8(bytes).ok()?;
    // Refuse DTD/ENTITY constructs outright so no XML expansion attack is possible.
    if contains_ascii_case_insensitive(text, "<!ENTITY")
        || contains_ascii_case_insensitive(text, "<!DOCTYPE")
    {
        return None;
    }

    let has_hdrgm_ns = text.contains("http://ns.adobe.com/hdr-gain-map/1.0/");
    let has_version = extract_xmp_scalar(text, "hdrgm:Version").is_some();
    let has_gainmap_semantic = extract_xmp_scalar(text, "Item:Semantic")
        .is_some_and(|v| v.eq_ignore_ascii_case("GainMap"))
        || text.contains("Item:Semantic=\"GainMap\"")
        || text.contains("Item:Semantic='GainMap'");

    let mut is_multichannel = false;
    let mut gm_max = None;
    let mut gm_min_multi = false;
    let mut gamma_multi = false;
    let mut off_sdr_multi = false;
    let mut off_hdr_multi = false;
    let mut cap_min = None;
    let mut cap_max = None;
    let mut base_is_hdr = None;
    let mut saw_any_hdrgm_field = false;

    if let Some((vals, multi)) = extract_xmp_numbers(text, "hdrgm:GainMapMax") {
        saw_any_hdrgm_field = true;
        is_multichannel |= multi;
        gm_max = vals.into_iter().reduce(f32::max);
    }
    if let Some((_, multi)) = extract_xmp_numbers(text, "hdrgm:GainMapMin") {
        saw_any_hdrgm_field = true;
        gm_min_multi = multi;
    }
    if let Some((_, multi)) = extract_xmp_numbers(text, "hdrgm:Gamma") {
        saw_any_hdrgm_field = true;
        gamma_multi = multi;
    }
    if let Some((_, multi)) = extract_xmp_numbers(text, "hdrgm:OffsetSDR") {
        saw_any_hdrgm_field = true;
        off_sdr_multi = multi;
    }
    if let Some((_, multi)) = extract_xmp_numbers(text, "hdrgm:OffsetHDR") {
        saw_any_hdrgm_field = true;
        off_hdr_multi = multi;
    }
    if let Some(raw) = extract_xmp_scalar(text, "hdrgm:HDRCapacityMin") {
        saw_any_hdrgm_field = true;
        cap_min = parse_finite_f32(raw);
    }
    if let Some(raw) = extract_xmp_scalar(text, "hdrgm:HDRCapacityMax") {
        saw_any_hdrgm_field = true;
        cap_max = parse_finite_f32(raw);
    }
    if let Some(raw) = extract_xmp_scalar(text, "hdrgm:BaseRenditionIsHDR") {
        saw_any_hdrgm_field = true;
        base_is_hdr = parse_xmp_bool(raw);
    }
    is_multichannel |= gm_min_multi || gamma_multi || off_sdr_multi || off_hdr_multi;

    let seen = has_version || saw_any_hdrgm_field || (has_hdrgm_ns && has_gainmap_semantic);
    if !seen {
        return None;
    }
    Some((
        true,
        ParsedFields {
            is_multichannel,
            gain_map_max_stops: gm_max,
            hdr_capacity_min: cap_min,
            hdr_capacity_max: cap_max,
            base_rendition_is_hdr: base_is_hdr,
        },
    ))
}

fn contains_ascii_case_insensitive(haystack: &str, needle: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || h.len() < n.len() {
        return false;
    }
    h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
}

/// Extract an XMP scalar from either `name="value"`, `name='value'`, or `<name>value</name>`.
fn extract_xmp_scalar<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    if let Some(attr) = extract_xml_attr(text, name) {
        return Some(attr.trim());
    }
    let inner = extract_xml_element_body(text, name)?;
    if inner.contains('<') {
        return None;
    }
    Some(inner.trim())
}

/// Extract 1 or 3 finite `f32` values from an XMP attribute or `<rdf:Seq><rdf:li>...</rdf:li></rdf:Seq>`.
fn extract_xmp_numbers(text: &str, name: &str) -> Option<(Vec<f32>, bool)> {
    if let Some(attr) = extract_xml_attr(text, name) {
        let mut out = Vec::new();
        for part in attr.split(|c: char| c.is_ascii_whitespace() || c == ',') {
            let token = part.trim();
            if token.is_empty() {
                continue;
            }
            if let Some(val) = parse_finite_f32(token) {
                out.push(val);
            }
        }
        return if out.is_empty() {
            None
        } else {
            let multi = out.len() >= 3;
            Some((out, multi))
        };
    }

    let body = extract_xml_element_body(text, name)?;
    if !body.contains("<rdf:li") {
        let val = parse_finite_f32(body.trim())?;
        return Some((vec![val], false));
    }

    let mut out = Vec::new();
    let mut cursor = body;
    while let Some(li_start) = cursor.find("<rdf:li") {
        let after_tag = &cursor[li_start + "<rdf:li".len()..];
        let Some(gt) = after_tag.find('>') else {
            break;
        };
        let content = &after_tag[gt + 1..];
        let Some(close) = content.find("</rdf:li>") else {
            break;
        };
        if let Some(val) = parse_finite_f32(content[..close].trim()) {
            out.push(val);
        }
        if out.len() >= 3 {
            break;
        }
        cursor = &content[close + "</rdf:li>".len()..];
    }
    if out.is_empty() {
        None
    } else {
        let multi = out.len() >= 3;
        Some((out, multi))
    }
}

fn extract_xml_attr<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let mut search = text;
    while let Some(idx) = search.find(name) {
        let valid_prev = idx == 0
            || matches!(
                search.as_bytes()[idx - 1],
                b' ' | b'\t' | b'\r' | b'\n' | b'<'
            );
        let after = &search[idx + name.len()..];
        if valid_prev {
            let trimmed = after.trim_start();
            if let Some(rest) = trimmed.strip_prefix('=') {
                let rest = rest.trim_start();
                let quote = rest.as_bytes().first().copied()?;
                if quote == b'"' || quote == b'\'' {
                    let value_start = &rest[1..];
                    let end = value_start.find(quote as char)?;
                    return Some(&value_start[..end]);
                }
            }
        }
        search = after;
    }
    None
}

fn extract_xml_element_body<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}");
    let close = format!("</{name}>");
    let mut search = text;
    while let Some(idx) = search.find(&open) {
        let after = &search[idx + open.len()..];
        let next = after.as_bytes().first().copied()?;
        if !matches!(next, b'>' | b' ' | b'\t' | b'\r' | b'\n') {
            search = after;
            continue;
        }
        let gt = after.find('>')?;
        if gt > 0 && after.as_bytes()[gt - 1] == b'/' {
            search = &after[gt + 1..];
            continue;
        }
        let body = &after[gt + 1..];
        let end = body.find(&close)?;
        return Some(&body[..end]);
    }
    None
}

fn parse_finite_f32(raw: &str) -> Option<f32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let val = trimmed.parse::<f32>().ok()?;
    val.is_finite().then_some(val)
}

fn parse_xmp_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

fn be_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    let raw: [u8; 2] = bytes.get(offset..offset + 2)?.try_into().ok()?;
    Some(u16::from_be_bytes(raw))
}

fn be_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let raw: [u8; 4] = bytes.get(offset..offset + 4)?.try_into().ok()?;
    Some(u32::from_be_bytes(raw))
}

fn be_i32(bytes: &[u8], offset: usize) -> Option<i32> {
    let raw: [u8; 4] = bytes.get(offset..offset + 4)?.try_into().ok()?;
    Some(i32::from_be_bytes(raw))
}

fn be_u_rational(bytes: &[u8], offset: usize) -> Option<f32> {
    let n = be_u32(bytes, offset)?;
    let d = be_u32(bytes, offset + 4)?;
    if d == 0 {
        return None;
    }
    let val = (f64::from(n) / f64::from(d)) as f32;
    val.is_finite().then_some(val)
}

fn be_s_rational(bytes: &[u8], offset: usize) -> Option<f32> {
    let n = be_i32(bytes, offset)?;
    let d = be_u32(bytes, offset + 4)?;
    if d == 0 {
        return None;
    }
    let val = (f64::from(n) / f64::from(d)) as f32;
    val.is_finite().then_some(val)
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
