// SPDX-License-Identifier: GPL-3.0-only
//! Fail-closed AV1 OBU framing checks for the AVIF decoder (R2 P1-A).

mod common;

use common::*;
use rv_image::{FormatKind, ImageError, decode_bytes};

fn push_bits(bits: &mut Vec<u8>, value: u32, count: usize) {
    for shift in (0..count).rev() {
        bits.push(((value >> shift) & 1) as u8);
    }
}

/// Replace the fixture's `mdat` payload with `mdat_payload`, padding the remaining extent with
/// a single size-delimited `OBU_PADDING` so the whole item stays strictly framed.
fn avif_with_custom_mdat_payload(mdat_payload: &[u8]) -> Vec<u8> {
    let mut bytes = fixture_bytes("good/avif/rgb6_3x2.avif");
    let mdat_pos = bytes
        .windows(4)
        .position(|w| w == b"mdat")
        .unwrap_or_else(|| panic!("mdat box present"));
    let size_bytes: [u8; 4] = bytes[mdat_pos - 4..mdat_pos]
        .try_into()
        .unwrap_or_else(|_| panic!("mdat size"));
    let mdat_size = u32::from_be_bytes(size_bytes) as usize;
    let payload_start = mdat_pos + 4;
    let payload_end = mdat_pos - 4 + mdat_size;
    let extent_len = payload_end - payload_start;
    assert!(
        mdat_payload.len() <= extent_len,
        "custom OBU payload fits within existing mdat extent"
    );
    bytes[payload_start..payload_start + mdat_payload.len()].copy_from_slice(mdat_payload);
    let mut rem_pos = payload_start + mdat_payload.len();
    let remaining = payload_end - rem_pos;
    if remaining >= 2 {
        assert!(
            remaining - 2 <= 127,
            "padding payload must fit a one-byte LEB128 size"
        );
        bytes[rem_pos] = 0x7A; // OBU_PADDING (type 15) + has_size_field = 1
        bytes[rem_pos + 1] = (remaining - 2) as u8;
        rem_pos += 2;
        bytes[rem_pos..payload_end].fill(0);
    } else {
        assert_eq!(
            remaining, 0,
            "mdat extent must not leave a single unfillable trailing byte"
        );
    }
    bytes
}

fn encode_av1_seq_hdr_obu(reduced: bool, width: u32, height: u32) -> Vec<u8> {
    let mut bits = Vec::new();
    push_bits(&mut bits, 0, 3); // seq_profile = 0
    push_bits(&mut bits, 1, 1); // still_picture = 1
    push_bits(&mut bits, u32::from(reduced), 1); // reduced_still_picture_header
    if reduced {
        push_bits(&mut bits, 0, 5); // seq_level_idx
    } else {
        push_bits(&mut bits, 0, 1); // timing_info_present_flag = 0
        push_bits(&mut bits, 0, 1); // initial_display_delay_present_flag = 0
        push_bits(&mut bits, 0, 5); // operating_points_cnt_minus_1 = 0
        push_bits(&mut bits, 0, 12); // operating_point_idc
        push_bits(&mut bits, 0, 5); // seq_level_idx
    }
    push_bits(&mut bits, 15, 4); // frame_width_bits_minus_1 = 15 (16 bits)
    push_bits(&mut bits, 15, 4); // frame_height_bits_minus_1 = 15 (16 bits)
    push_bits(&mut bits, width - 1, 16);
    push_bits(&mut bits, height - 1, 16);
    while !bits.len().is_multiple_of(8) {
        bits.push(0);
    }
    let mut payload = Vec::new();
    for chunk in bits.chunks(8) {
        let mut byte = 0u8;
        for &bit in chunk {
            byte = (byte << 1) | bit;
        }
        payload.push(byte);
    }
    payload.resize(payload.len().max(12), 0);
    let mut obu = vec![0x0A, payload.len() as u8]; // OBU_SEQUENCE_HEADER + has_size_field
    obu.extend_from_slice(&payload);
    obu
}

#[test]
fn avif_rejects_non_reduced_and_duplicate_sequence_headers() {
    // Vector 1 (R2 P1-A): reduced_still_picture_header=0 lets frame_size_override_flag=1 bypass
    // max_frame_width/height inside rav1d when frame_size_limit is unset.
    let non_reduced = encode_av1_seq_hdr_obu(false, 2, 2);
    expect_unsupported(
        decode_bytes(
            &avif_with_custom_mdat_payload(&non_reduced),
            Some(FormatKind::Avif),
        ),
        "non-reduced AV1 sequence header must be rejected fail-closed",
    );

    // Vector 2 (R2 P1-A): second OBU_SEQUENCE_HEADER overrides rav1d state.seq_hdr.
    let mut dual_seq = encode_av1_seq_hdr_obu(true, 3, 2);
    dual_seq.extend_from_slice(&encode_av1_seq_hdr_obu(true, 20_000, 2));
    expect_unsupported(
        decode_bytes(
            &avif_with_custom_mdat_payload(&dual_seq),
            Some(FormatKind::Avif),
        ),
        "duplicate AV1 sequence header must be rejected fail-closed",
    );
}

#[test]
fn avif_rejects_forbidden_obu_header_bit() {
    let result = decode_bytes(
        &avif_with_custom_mdat_payload(&[0x80]),
        Some(FormatKind::Avif),
    );
    assert!(
        matches!(result, Err(ImageError::Decode(_))),
        "forbidden OBU header bit must be a Decode error: {result:?}"
    );
}

#[test]
fn avif_rejects_obu_without_size_field() {
    let result = decode_bytes(
        &avif_with_custom_mdat_payload(&[0x08]),
        Some(FormatKind::Avif),
    );
    assert!(
        matches!(result, Err(ImageError::Unsupported(_))),
        "unframed OBU without a size field must be Unsupported: {result:?}"
    );
}

#[test]
fn avif_rejects_empty_or_missing_sequence_header() {
    let empty = decode_bytes(
        &avif_with_custom_mdat_payload(&[0x0A, 0x00]),
        Some(FormatKind::Avif),
    );
    assert!(
        matches!(empty, Err(ImageError::Decode(_))),
        "empty sequence-header OBU must be a Decode error: {empty:?}"
    );
    let missing = decode_bytes(
        &avif_with_custom_mdat_payload(&[0x7A, 0x00]),
        Some(FormatKind::Avif),
    );
    assert!(
        matches!(missing, Err(ImageError::Decode(_))),
        "padding-only payload must be a Decode error: {missing:?}"
    );
}

#[test]
fn avif_frame_error_after_decode_frame_exit_is_returned_without_aborting() {
    // Backports rav1d#1497: a malformed tile used to hit `on_error` after
    // `rav1d_decode_frame_exit` took `frame_hdr`, turning the panic into a
    // non-unwinding abort across the C ABI. The patched decoder must return a
    // normal Decode error while the process stays alive.
    let bytes = fixture_bytes("bad/avif_rav1d_frame_error.avif");
    let result = decode_bytes(&bytes, Some(FormatKind::Avif));
    assert!(
        matches!(result, Err(ImageError::Decode(_))),
        "corrupt AVIF frame must return a Decode error without aborting: {result:?}"
    );
}
