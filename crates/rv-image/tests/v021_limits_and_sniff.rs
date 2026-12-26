// SPDX-License-Identifier: GPL-3.0-only
//! v0.2.1 T-2 codec limit regression tests.

mod common;

use common::*;
use rv_core::{FormatKind, ImageError};
use rv_image::{DecodeLimits, decode_bytes, decode_bytes_with_limits};

fn push_bits_le(bits: &mut Vec<u8>, value: u32, count: usize) {
    for idx in 0..count {
        bits.push(((value >> idx) & 1) as u8);
    }
}

fn push_u32_13bit(bits: &mut Vec<u8>, value: u32) {
    assert!((2..=8192).contains(&value), "value must fit 13-bit offset");
    push_bits_le(bits, 1, 2); // U32 selector 1: 13-bit offset
    push_bits_le(bits, value - 1, 13);
}

/// Raw JPEG XL codestream with only the image header (`all_default` metadata).
fn jxl_header_only(width: u32, height: u32) -> Vec<u8> {
    let mut bits = Vec::new();
    push_bits_le(&mut bits, 0, 1); // div8 = false
    push_u32_13bit(&mut bits, height);
    push_bits_le(&mut bits, 0, 3); // ratio = 0
    push_u32_13bit(&mut bits, width);
    push_bits_le(&mut bits, 1, 1); // metadata all_default = true
    push_bits_le(&mut bits, 1, 1); // metadata default_m = true
    let mut out = vec![0xFF, 0x0A];
    for chunk in bits.chunks(8) {
        let mut byte = 0u8;
        for (idx, &bit) in chunk.iter().enumerate() {
            byte |= bit << idx;
        }
        out.push(byte);
    }
    out
}

#[test]
fn alpha_avif_fixture_decodes_transparent_pixels() {
    let bytes = fixture_bytes("good/avif/alpha_16x16.avif");
    let image = decode_bytes(&bytes, Some(FormatKind::Avif)).expect("decode alpha avif fixture");
    assert_eq!((image.width, image.height), (16, 16));
    let alphas: Vec<u8> = image
        .as_rgba8()
        .expect("alpha AVIF decodes as RGBA8")
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| pixel[3])
        .collect();
    assert!(
        alphas.iter().any(|&alpha| alpha > 0 && alpha < 255)
            || (alphas.contains(&0) && alphas.contains(&255)),
        "alpha fixture must contain real transparency, got alpha values: {alphas:?}"
    );
}

#[test]
fn jxl_header_only_5000x4000_is_rejected_as_too_large() {
    let bytes = jxl_header_only(5000, 4000);
    let result = decode_bytes(&bytes, Some(FormatKind::Jxl));
    assert!(
        matches!(result, Err(ImageError::TooLarge(_))),
        "20 MP JXL must exceed the VarDCT budget and fail closed: {result:?}"
    );
}

#[test]
fn jxl_header_only_16mp_vardct_budget_is_rejected_as_too_large() {
    let bytes = jxl_header_only(4000, 4000);
    let result = decode_bytes(&bytes, Some(FormatKind::Jxl));
    assert!(
        matches!(result, Err(ImageError::TooLarge(_))),
        "16 MP without a trusted frame header must fall back to 32 B/px and fail closed: {result:?}"
    );
}

#[test]
fn jxl_rgba16_output_buffer_is_counted_in_precheck() {
    let bytes = fixture_bytes("good/jxl/rgba16_modular_32x32.jxl");
    let image = decode_bytes(&bytes, Some(FormatKind::Jxl)).expect("decode rgba16 jxl fixture");
    assert_eq!((image.width, image.height), (32, 32));
    let limits = DecodeLimits {
        max_decode_alloc: 30_000,
        ..DecodeLimits::DEFAULT
    };
    let result = decode_bytes_with_limits(&bytes, Some(FormatKind::Jxl), limits);
    assert!(
        matches!(result, Err(ImageError::TooLarge(_))),
        "32x32 Modular Rgba16 needs 32 B/px including output overhead and must fail closed: {result:?}"
    );
}

#[test]
fn jxl_rgbaf32_output_buffer_is_counted_in_precheck() {
    let bytes = fixture_bytes("good/jxl/rgba_f32_modular_32x32.jxl");
    let image = decode_bytes(&bytes, Some(FormatKind::Jxl)).expect("decode float rgba jxl fixture");
    assert_eq!((image.width, image.height), (32, 32));
    let limits = DecodeLimits {
        max_decode_alloc: 30_000,
        ..DecodeLimits::DEFAULT
    };
    let result = decode_bytes_with_limits(&bytes, Some(FormatKind::Jxl), limits);
    assert!(
        matches!(result, Err(ImageError::TooLarge(_))),
        "32x32 Modular Rgba32F needs 40 B/px including output overhead and must fail closed: {result:?}"
    );
}
