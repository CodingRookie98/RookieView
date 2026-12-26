// SPDX-License-Identifier: GPL-3.0-only
//! BL-065 bitstream-level JPEG integrity guard.
//!
//! Normal JPEGs take a pure-std EOI fast path (including camera/MPF/XMP trailing bytes after
//! EOI). Only when EOI is absent do we ask zune-jpeg 0.5.17 strict raw output how many complete
//! iMCU rows the bitstream actually yields. No pixel-color heuristic is ever used.

use std::panic::{AssertUnwindSafe, catch_unwind};

use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::DecodeLimits;

/// Classification of a JPEG container's end-of-image and scan completeness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JpegIntegrity {
    /// EOI marker found after a start-of-scan; fast path, zero extra work.
    EoiPresent,
    /// Bytes do not start with SOI (guard leaves error reporting to the decoder).
    NotJpeg,
    /// Complete scan MCUs decoded but trailing EOI is missing: display + warn.
    CompleteMissingEoi { mcu_rows: u32 },
    /// At least one complete iMCU row decoded before truncation: display partial + warn.
    Partial { decoded_mcu_rows: u32 },
    /// EOI absent and no SOS marker exists: fatal corrupted/truncated JPEG.
    NoScan,
    /// EOI absent and strict bitstream decode yielded zero complete iMCU rows: fatal.
    NoDecodedRows,
}

impl JpegIntegrity {
    /// Whether decoding must fail with ImageError::Decode (structured DecodeCorrupt).
    pub fn is_fatal(self) -> bool {
        matches!(self, Self::NoScan | Self::NoDecodedRows)
    }

    /// Warning to log when a recoverable truncated JPEG is rendered.
    pub fn warning(self) -> Option<&'static str> {
        match self {
            Self::CompleteMissingEoi { .. } => Some("JPEG missing trailing EOI marker"),
            Self::Partial { .. } => Some("truncated JPEG: partial scan decoded"),
            Self::EoiPresent | Self::NotJpeg | Self::NoScan | Self::NoDecodedRows => None,
        }
    }

    /// Number of bitstream-complete iMCU rows observed (0 on the EOI fast path).
    pub fn decoded_mcu_rows(self) -> u32 {
        match self {
            Self::CompleteMissingEoi { mcu_rows } => mcu_rows,
            Self::Partial { decoded_mcu_rows } => decoded_mcu_rows,
            Self::EoiPresent | Self::NotJpeg | Self::NoScan | Self::NoDecodedRows => 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MarkerScan {
    Eoi,
    MissingEoi,
    MissingSos,
}

fn be_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    let raw: [u8; 2] = bytes.get(offset..offset + 2)?.try_into().ok()?;
    Some(u16::from_be_bytes(raw))
}

/// Pure-std marker walk: skip length-prefixed segments and entropy-coded scan data
/// (FF 00 byte stuffing and FF D0..D7 restart markers) until EOI.
fn scan_for_eoi(bytes: &[u8]) -> MarkerScan {
    if bytes.len() < 2 || bytes[0] != 0xff || bytes[1] != 0xd8 {
        return MarkerScan::MissingSos;
    }
    let mut pos = 2usize;
    let mut seen_sos = false;
    while pos < bytes.len() {
        if seen_sos {
            // Entropy-coded scan data: skip bytes until a real marker.
            while pos < bytes.len() {
                if bytes[pos] != 0xff {
                    pos += 1;
                    continue;
                }
                if pos + 1 >= bytes.len() {
                    return MarkerScan::MissingEoi;
                }
                let next = bytes[pos + 1];
                if next == 0x00 {
                    pos += 2;
                    continue;
                }
                if (0xd0..=0xd7).contains(&next) {
                    pos += 2;
                    continue;
                }
                if next == 0xff {
                    pos += 1;
                    continue;
                }
                if next == 0xd9 {
                    return MarkerScan::Eoi;
                }
                break;
            }
            if pos >= bytes.len() {
                return MarkerScan::MissingEoi;
            }
        }
        if bytes.get(pos) != Some(&0xff) {
            // Resynchronize to next marker boundary.
            pos += 1;
            continue;
        }
        while pos < bytes.len() && bytes[pos] == 0xff {
            pos += 1;
        }
        let Some(&marker) = bytes.get(pos) else {
            return MarkerScan::MissingEoi;
        };
        pos += 1;
        match marker {
            0x00 | 0x01 | 0xd0..=0xd8 => continue,
            0xd9 => {
                return if seen_sos {
                    MarkerScan::Eoi
                } else {
                    MarkerScan::MissingSos
                };
            }
            _ => {}
        }
        let Some(segment_len) = be_u16(bytes, pos).map(usize::from) else {
            return MarkerScan::MissingEoi;
        };
        if segment_len < 2 {
            return MarkerScan::MissingEoi;
        }
        let Some(segment_end) = pos.checked_add(segment_len) else {
            return MarkerScan::MissingEoi;
        };
        if segment_end > bytes.len() {
            return if marker == 0xda {
                MarkerScan::MissingEoi
            } else {
                MarkerScan::MissingSos
            };
        }
        if marker == 0xda {
            seen_sos = true;
        }
        pos = segment_end;
    }
    if seen_sos {
        MarkerScan::MissingEoi
    } else {
        MarkerScan::MissingSos
    }
}

/// Count complete raw iMCU rows using zune-jpeg strict mode and raw plane output.
/// Returns (row_count, reached_complete_status).
fn count_complete_imcu_rows(bytes: &[u8], limits: DecodeLimits) -> Option<(u32, bool)> {
    let options = DecoderOptions::default().set_strict_mode(true);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder.decode_headers().ok()?;
    let (width, height) = decoder.output_dimensions()?;
    let width_u32 = u32::try_from(width).ok()?;
    let height_u32 = u32::try_from(height).ok()?;
    crate::check_dimensions_with(width_u32, height_u32, limits).ok()?;
    let mut raw = decoder.raw_output();
    raw.set_input_complete();
    let layout = raw.layout()?;
    let count = raw.num_components()?;
    if count == 0 || count > layout.len() {
        return None;
    }
    let mut strides = Vec::with_capacity(count);
    let mut sizes = Vec::with_capacity(count);
    for plane in &layout[..count] {
        let stride = plane.stride.max(plane.width);
        let size = stride
            .checked_mul(plane.vertical_sampling_factor.max(1))?
            .checked_mul(8)?;
        // Guard allocation for hostile headers before the decoder allocates anything.
        let memory_estimate = (width_u32 as u64)
            .saturating_mul(height_u32 as u64)
            .saturating_mul(8);
        if memory_estimate > limits.max_decode_alloc {
            return None;
        }
        if size > 16 * 1024 * 1024 || stride == 0 {
            return None;
        }
        strides.push(stride);
        sizes.push(size);
    }
    let max_rows = height_u32.min(65_535);
    let mut rows: u32 = 0;
    for _ in 0..=max_rows.saturating_add(1) {
        let mut storage: Vec<Vec<u8>> = sizes.iter().map(|&size| vec![0u8; size]).collect();
        let mut planes: Vec<&mut [u8]> = storage.iter_mut().map(Vec::as_mut_slice).collect();
        match raw.decode_next_imcu_row(&mut planes, &strides) {
            Ok(zune_jpeg::RawImcuRowStatus::RowReady { .. }) => {
                rows = rows.saturating_add(1);
            }
            Ok(zune_jpeg::RawImcuRowStatus::Complete) => {
                return Some((rows, true));
            }
            Ok(_) => {
                // NeedMoreInput on a fixed final buffer means the entropy stream is truncated.
                return Some((rows, false));
            }
            Err(error) => {
                if error.is_recoverable_eof() || rows > 0 {
                    return Some((rows, false));
                }
                return None;
            }
        }
    }
    Some((rows, false))
}

/// Inspect a JPEG's EOI/bitstream integrity without decoding color pixels.
pub fn inspect_jpeg_integrity(bytes: &[u8], limits: DecodeLimits) -> JpegIntegrity {
    if bytes.len() < 2 || bytes[0] != 0xff || bytes[1] != 0xd8 {
        return JpegIntegrity::NotJpeg;
    }
    match scan_for_eoi(bytes) {
        MarkerScan::Eoi => JpegIntegrity::EoiPresent,
        MarkerScan::MissingSos => JpegIntegrity::NoScan,
        MarkerScan::MissingEoi => {
            // zune-jpeg only commits the final iMCU row after seeing EOI. Append a synthetic
            // EOI to the validation copy so strict raw decoding distinguishes complete MCUs
            // with only a missing marker from a genuinely truncated final row. Pixel decode
            // still consumes the original unmodified bytes.
            let mut patched = bytes.to_vec();
            patched.extend_from_slice(&[0xff, 0xd9]);
            let rows = catch_unwind(AssertUnwindSafe(|| {
                count_complete_imcu_rows(&patched, limits)
            }))
            .ok()
            .flatten();
            match rows {
                Some((0, _)) | None => JpegIntegrity::NoDecodedRows,
                Some((mcu_rows, true)) => JpegIntegrity::CompleteMissingEoi { mcu_rows },
                Some((decoded_mcu_rows, false)) => JpegIntegrity::Partial { decoded_mcu_rows },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_jpeg_bytes_are_left_to_decoder_errors() {
        assert_eq!(
            inspect_jpeg_integrity(b"plain text", DecodeLimits::DEFAULT),
            JpegIntegrity::NotJpeg
        );
    }

    #[test]
    fn soi_without_scan_is_fatal() {
        assert_eq!(
            inspect_jpeg_integrity(&[0xff, 0xd8, 0xff, 0xd9], DecodeLimits::DEFAULT),
            JpegIntegrity::NoScan
        );
        assert!(JpegIntegrity::NoScan.is_fatal());
    }
}
