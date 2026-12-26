// SPDX-License-Identifier: GPL-3.0-only
//! v0.3.0 T-2 color-management, ICC/cICP extraction, Rgba16F and DecodeLimits contracts.

mod common;

use std::io::Cursor;
use std::sync::Arc;

use common::{fixture_bytes, rgba_at};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::tiff::TiffEncoder;
use image::codecs::webp::WebPEncoder;
use image::{ExtendedColorType, ImageEncoder};
use moxcms::ColorProfile;
use rv_core::{
    ColorInfo, ColorManagementMode, ColorPrimaries, HdrMetadata, MAX_ICC_PROFILE_BYTES,
    TransferFunction, half_to_f32,
};
use rv_image::color::{
    CicpFields, ColorTransformOutcome, apply_color_management_rgba8, color_info_from_icc_bytes,
    f32_to_f16, parse_avif_color_metadata, parse_icc_profile, parse_png_color_metadata,
};
use rv_image::{DecodeLimits, FormatKind, ImageError, decode_bytes, decode_bytes_with_limits};

fn p3_icc() -> Vec<u8> {
    ColorProfile::new_display_p3()
        .encode()
        .unwrap_or_else(|error| panic!("encode synthetic Display P3 ICC: {error}"))
}

fn adobe_icc() -> Vec<u8> {
    ColorProfile::new_adobe_rgb()
        .encode()
        .unwrap_or_else(|error| panic!("encode synthetic Adobe RGB ICC: {error}"))
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn insert_png_chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    let ihdr_len = u32::from_be_bytes([png[8], png[9], png[10], png[11]]) as usize;
    let insert_at = 8 + 12 + ihdr_len;
    let mut chunk = Vec::with_capacity(12 + data.len());
    chunk.extend_from_slice(&(data.len() as u32).to_be_bytes());
    chunk.extend_from_slice(kind);
    chunk.extend_from_slice(data);
    let checksum = crc32(&chunk[4..]);
    chunk.extend_from_slice(&checksum.to_be_bytes());
    png.splice(insert_at..insert_at, chunk);
}

fn encode_png_rgba8(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let encoder = PngEncoder::new(&mut out);
    encoder
        .write_image(pixels, width, height, ExtendedColorType::Rgba8)
        .unwrap_or_else(|error| panic!("encode PNG: {error}"));
    out
}

fn encode_png_with_icc(width: u32, height: u32, pixels: &[u8], icc: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = PngEncoder::new(&mut out);
    encoder
        .set_icc_profile(icc.to_vec())
        .unwrap_or_else(|error| panic!("PNG encoder accepts ICC: {error}"));
    encoder
        .write_image(pixels, width, height, ExtendedColorType::Rgba8)
        .unwrap_or_else(|error| panic!("encode PNG with ICC: {error}"));
    out
}

fn encode_jpeg_with_icc(width: u32, height: u32, rgb: &[u8], icc: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut out, 92);
    encoder
        .set_icc_profile(icc.to_vec())
        .unwrap_or_else(|error| panic!("JPEG encoder accepts ICC: {error}"));
    encoder
        .write_image(rgb, width, height, ExtendedColorType::Rgb8)
        .unwrap_or_else(|error| panic!("encode JPEG with ICC: {error}"));
    out
}

fn encode_webp_with_icc(width: u32, height: u32, rgba: &[u8], icc: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = WebPEncoder::new_lossless(&mut out);
    encoder
        .set_icc_profile(icc.to_vec())
        .unwrap_or_else(|error| panic!("WebP encoder accepts ICC: {error}"));
    encoder
        .write_image(rgba, width, height, ExtendedColorType::Rgba8)
        .unwrap_or_else(|error| panic!("encode WebP with ICC: {error}"));
    out
}

fn encode_tiff_with_icc(width: u32, height: u32, rgba: &[u8], icc: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut cursor = Cursor::new(&mut out);
        let mut encoder = TiffEncoder::new(&mut cursor);
        encoder
            .set_icc_profile(icc.to_vec())
            .unwrap_or_else(|error| panic!("TIFF encoder accepts ICC: {error}"));
        encoder
            .write_image(rgba, width, height, ExtendedColorType::Rgba8)
            .unwrap_or_else(|error| panic!("encode TIFF with ICC: {error}"));
    }
    out
}

fn gif_with_icc(base: &[u8], icc: &[u8]) -> Vec<u8> {
    assert!(base.starts_with(b"GIF8"));
    let packed = base[10];
    let gct_size = if packed & 0x80 != 0 {
        3 * (1usize << (usize::from(packed & 0x07) + 1))
    } else {
        0
    };
    let pos = 13 + gct_size;
    let mut extension = vec![0x21, 0xff, 0x0b];
    extension.extend_from_slice(b"ICCRGBG1012");
    for chunk in icc.chunks(255) {
        extension.push(u8::try_from(chunk.len()).unwrap_or(255));
        extension.extend_from_slice(chunk);
    }
    extension.push(0);
    let mut out = Vec::new();
    out.extend_from_slice(&base[..pos]);
    out.extend_from_slice(&extension);
    out.extend_from_slice(&base[pos..]);
    out
}

fn be16_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    out
}

fn rgba_pixels(width: u32, height: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            pixels.extend_from_slice(&[
                ((x * 31) % 256) as u8,
                ((y * 47) % 256) as u8,
                (((x + y) * 59) % 256) as u8,
                255,
            ]);
        }
    }
    pixels
}

fn rgb_pixels(width: u32, height: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            pixels.extend_from_slice(&[
                ((x * 31) % 256) as u8,
                ((y * 47) % 256) as u8,
                (((x + y) * 59) % 256) as u8,
            ]);
        }
    }
    pixels
}

#[test]
fn icc_guard_rejects_oversized_and_malformed_profiles_and_falls_back_to_srgb() {
    let p3 = p3_icc();
    let guarded = parse_icc_profile(&p3).expect("valid Display P3 ICC parses");
    assert_eq!(guarded.description(), Some("Display P3"));
    let p3_info = guarded.color_info();
    assert_eq!(p3_info.primaries, ColorPrimaries::DisplayP3);
    assert_eq!(p3_info.transfer, TransferFunction::Srgb);
    assert!(!p3_info.is_hdr);
    assert_eq!(p3_info.icc_profile.as_deref(), Some(p3.as_slice()));

    let adobe = adobe_icc();
    let adobe_info = color_info_from_icc_bytes(&adobe);
    assert_eq!(adobe_info.primaries, ColorPrimaries::AdobeRgb);
    assert_eq!(
        adobe_info.icc_description.as_deref(),
        Some("Adobe RGB 1998")
    );

    for malformed in [
        b"not an ICC profile".as_slice(),
        &[0u8, 0, 2, 86],
        &p3[..p3.len() / 2],
        &p3[..31.min(p3.len())],
    ] {
        assert!(
            parse_icc_profile(malformed).is_err(),
            "malformed ICC must be rejected ({} bytes)",
            malformed.len()
        );
        let info = color_info_from_icc_bytes(malformed);
        assert_eq!(
            info,
            ColorInfo::srgb(),
            "malformed ICC must fail closed to sRGB"
        );
        assert!(info.icc_profile.is_none());
    }

    // Every truncation prefix must return cleanly (no panic) from the guarded parser.
    for cut in 0..p3.len().min(128) {
        let _ = parse_icc_profile(&p3[..cut]);
    }

    let oversized = vec![0u8; MAX_ICC_PROFILE_BYTES + 1];
    assert_eq!(
        parse_icc_profile(&oversized).err(),
        Some(rv_image::color::ColorError::ProfileTooLarge {
            bytes: MAX_ICC_PROFILE_BYTES + 1,
            limit: MAX_ICC_PROFILE_BYTES,
        })
    );
    assert_eq!(
        color_info_from_icc_bytes(&oversized),
        ColorInfo::srgb(),
        ">4 MiB ICC must fall back to sRGB without attaching the bytes"
    );

    // Applying an oversized/malformed embedded profile must leave pixels untouched and warn.
    let mut pixels = [200u8, 120, 80, 255];
    let mut too_large_info = adobe_info;
    too_large_info.icc_profile = Some(Arc::from(oversized.into_boxed_slice()));
    let report = apply_color_management_rgba8(
        &mut pixels,
        &too_large_info,
        ColorManagementMode::Srgb,
        None,
    );
    assert_eq!(report.outcome, ColorTransformOutcome::FallbackSrgb);
    assert!(report.warning.is_some());
    assert_eq!(
        pixels,
        [200, 120, 80, 255],
        "rejected ICC must not mutate pixels"
    );

    let mut pixels = [64u8, 192, 96, 255];
    let mut malformed_info = p3_info;
    malformed_info.icc_profile = Some(Arc::from(b"broken ICC bytes".as_slice()));
    let report = apply_color_management_rgba8(
        &mut pixels,
        &malformed_info,
        ColorManagementMode::Srgb,
        None,
    );
    assert_eq!(report.outcome, ColorTransformOutcome::FallbackSrgb);
    assert!(report.warning.is_some());
    assert_eq!(pixels, [64, 192, 96, 255]);
}

#[test]
fn moxcms_display_p3_and_adobe_rgb_to_srgb_are_numerically_accurate() {
    let p3_info = color_info_from_icc_bytes(&p3_icc());
    let adobe_info = color_info_from_icc_bytes(&adobe_icc());

    // Expected values are the moxcms 0.8.2 8-bit RGBA transform results (rounded to u8).
    for (input, expected, label) in [
        (
            [200u8, 120, 80, 255],
            [213u8, 115, 71, 255],
            "Display P3 warm",
        ),
        (
            [64u8, 192, 96, 255],
            [0u8, 195, 83, 255],
            "Display P3 green mix",
        ),
        (
            [128u8, 128, 128, 255],
            [128u8, 128, 128, 255],
            "Display P3 neutral",
        ),
    ] {
        let mut pixels = input;
        let report =
            apply_color_management_rgba8(&mut pixels, &p3_info, ColorManagementMode::Srgb, None);
        assert_eq!(
            report.outcome,
            ColorTransformOutcome::ConvertedSrgb,
            "{label}"
        );
        for channel in 0..4 {
            assert!(
                pixels[channel].abs_diff(expected[channel]) <= 2,
                "{label}: got {pixels:?}, expected {expected:?} tolerance 2"
            );
        }
    }

    for (input, expected, label) in [
        (
            [200u8, 120, 80, 255],
            [224u8, 121, 77, 255],
            "Adobe RGB warm",
        ),
        (
            [64u8, 192, 96, 255],
            [0u8, 193, 88, 255],
            "Adobe RGB green mix",
        ),
        (
            [128u8, 128, 128, 255],
            [129u8, 129, 129, 255],
            "Adobe RGB neutral",
        ),
    ] {
        let mut pixels = input;
        let report =
            apply_color_management_rgba8(&mut pixels, &adobe_info, ColorManagementMode::Srgb, None);
        assert_eq!(
            report.outcome,
            ColorTransformOutcome::ConvertedSrgb,
            "{label}"
        );
        for channel in 0..4 {
            assert!(
                pixels[channel].abs_diff(expected[channel]) <= 2,
                "{label}: got {pixels:?}, expected {expected:?} tolerance 2"
            );
        }
    }

    // CICP Display P3 (primaries 12, transfer sRGB 13) converts like the ICC profile.
    let cicp_p3 = CicpFields {
        primaries: 12,
        transfer: 13,
        matrix: 0,
        full_range: true,
    }
    .color_info();
    assert_eq!(cicp_p3.primaries, ColorPrimaries::DisplayP3);
    let mut pixels = [200u8, 120, 80, 255];
    let report =
        apply_color_management_rgba8(&mut pixels, &cicp_p3, ColorManagementMode::Srgb, None);
    assert_eq!(report.outcome, ColorTransformOutcome::ConvertedSrgb);
    for channel in 0..4 {
        assert!(
            pixels[channel].abs_diff([213, 115, 71, 255][channel]) <= 3,
            "CICP P3 warm: {pixels:?}"
        );
    }

    // Off bypasses all conversion.
    let mut pixels = [200u8, 120, 80, 255];
    let report =
        apply_color_management_rgba8(&mut pixels, &p3_info, ColorManagementMode::Off, None);
    assert_eq!(report.outcome, ColorTransformOutcome::BypassedOff);
    assert!(report.warning.is_none());
    assert_eq!(pixels, [200, 120, 80, 255]);

    // Monitor mode with a valid monitor profile targets that profile.
    let adobe = adobe_icc();
    let mut pixels = [64u8, 192, 96, 255];
    let report = apply_color_management_rgba8(
        &mut pixels,
        &p3_info,
        ColorManagementMode::Monitor,
        Some(&adobe),
    );
    assert_eq!(report.outcome, ColorTransformOutcome::ConvertedMonitor);
    assert!(report.warning.is_none());
    for channel in 0..4 {
        assert!(
            pixels[channel].abs_diff([96, 194, 92, 255][channel]) <= 2,
            "P3 -> Adobe monitor: {pixels:?}"
        );
    }

    // Missing or malformed monitor ICC safely falls back to sRGB.
    for monitor in [None, Some(b"bad monitor ICC".as_slice())] {
        let mut pixels = [64u8, 192, 96, 255];
        let report = apply_color_management_rgba8(
            &mut pixels,
            &p3_info,
            ColorManagementMode::Monitor,
            monitor,
        );
        assert_eq!(report.outcome, ColorTransformOutcome::MonitorFallbackSrgb);
        assert!(report.warning.is_some());
        for channel in 0..4 {
            assert!(
                pixels[channel].abs_diff([0, 195, 83, 255][channel]) <= 2,
                "monitor fallback sRGB: {pixels:?}"
            );
        }
    }
}

#[test]
fn png_icc_cicp_clli_mdcv_extraction_and_srgb_fallback_are_wired() {
    let p3 = p3_icc();
    let encoded = encode_png_with_icc(2, 2, &rgba_pixels(2, 2), &p3);
    let decoded = decode_bytes(&encoded, Some(FormatKind::Png)).expect("PNG with iCCP");
    assert!(decoded.as_rgba8().is_some(), "8-bit SDR PNG stays RGBA8");
    assert_eq!(decoded.color.primaries, ColorPrimaries::DisplayP3);
    assert_eq!(decoded.color.transfer, TransferFunction::Srgb);
    assert!(!decoded.color.is_hdr);
    assert_eq!(decoded.color.icc_description.as_deref(), Some("Display P3"));
    assert_eq!(decoded.color.icc_profile.as_deref(), Some(p3.as_slice()));

    // 8-bit SDR PNG with cICP Display P3 + cLLI + mDCV static metadata stays RGBA8.
    let mut sdr_png = encode_png_rgba8(2, 2, &rgba_pixels(2, 2));
    insert_png_chunk(&mut sdr_png, b"cICP", &[12, 13, 0, 1]);
    let mut clli = Vec::new();
    clli.extend_from_slice(&10_000_000u32.to_be_bytes());
    clli.extend_from_slice(&4_000_000u32.to_be_bytes());
    insert_png_chunk(&mut sdr_png, b"cLLI", &clli);
    let mut mdcv = vec![0u8; 16];
    mdcv.extend_from_slice(&10_000_000u32.to_be_bytes());
    mdcv.extend_from_slice(&50u32.to_be_bytes());
    insert_png_chunk(&mut sdr_png, b"mDCV", &mdcv);
    let parsed = parse_png_color_metadata(&sdr_png);
    let cicp = parsed.cicp.expect("cICP chunk parsed");
    assert_eq!((cicp.primaries, cicp.transfer, cicp.matrix), (12, 13, 0));
    assert!(cicp.full_range);
    let decoded = decode_bytes(&sdr_png, Some(FormatKind::Png)).expect("PNG cICP SDR");
    assert_eq!(decoded.byte_len(), 2 * 2 * 4);
    assert_eq!(decoded.color.primaries, ColorPrimaries::DisplayP3);
    assert_eq!(decoded.color.transfer, TransferFunction::Srgb);
    assert!(!decoded.color.is_hdr);
    assert_eq!(
        decoded.color.hdr_metadata,
        Some(HdrMetadata {
            max_cll: Some(1000),
            max_fall: Some(400),
            mastering_max_luminance: Some(1000),
            mastering_min_luminance: Some(50),
        })
    );

    // 8-bit PNG with HDR cICP (BT.2020 + PQ) becomes linear RGBA16F.
    let mut hdr_png = encode_png_rgba8(32, 32, &{
        let mut pixels = vec![128u8; 32 * 32 * 4];
        for px in pixels.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        pixels[0..4].copy_from_slice(&[255, 255, 255, 255]);
        pixels[4..8].copy_from_slice(&[0, 0, 0, 255]);
        pixels
    });
    insert_png_chunk(&mut hdr_png, b"cICP", &[9, 16, 0, 0]);
    let mut clli = Vec::new();
    clli.extend_from_slice(&10_000_000u32.to_be_bytes());
    clli.extend_from_slice(&4_000_000u32.to_be_bytes());
    insert_png_chunk(&mut hdr_png, b"cLLI", &clli);
    let decoded = decode_bytes(&hdr_png, Some(FormatKind::Png)).expect("cICP HDR PNG");
    assert_eq!((decoded.width, decoded.height), (32, 32));
    assert_eq!(
        decoded.byte_len(),
        32 * 32 * 8,
        "Rgba16F is 8 bytes per pixel"
    );
    let words = decoded.as_rgba16f().expect("cICP HDR PNG must be Rgba16F");
    assert_eq!(words.len(), 32 * 32 * 4);
    assert_eq!(
        words[0], 0x3c00,
        "PQ white must linearize to 1.0 in binary16"
    );
    assert_eq!((words[1], words[2], words[3]), (0x3c00, 0x3c00, 0x3c00));
    assert_eq!(
        (words[4], words[5], words[6]),
        (0, 0, 0),
        "black stays zero"
    );
    assert!(
        words.as_chunks::<4>().0.iter().all(|p| p[3] == 0x3c00),
        "alpha preserved opaque"
    );
    assert_eq!(decoded.color.primaries, ColorPrimaries::Bt2020);
    assert_eq!(decoded.color.transfer, TransferFunction::Linear);
    assert!(decoded.color.is_hdr);
    assert_eq!(
        decoded.color.hdr_metadata.and_then(|m| m.max_cll),
        Some(1000)
    );

    // Peak = native PNG buffer (4 KiB) + to_rgba32f conversion buffer (16 B/px = 16 KiB)
    // + final Rgba16F output (8 B/px = 8 KiB) = 28_672 bytes for 32x32.
    let fail_limits = DecodeLimits {
        max_decode_alloc: 28_671,
        ..DecodeLimits::DEFAULT
    };
    let err = decode_bytes_with_limits(&hdr_png, Some(FormatKind::Png), fail_limits)
        .expect_err("28_671 bytes cannot hold native + f32 conversion + RGBA16F");
    assert!(matches!(err, ImageError::TooLarge(_)), "got {err:?}");
    let ok_limits = DecodeLimits {
        max_decode_alloc: 28_672,
        ..DecodeLimits::DEFAULT
    };
    decode_bytes_with_limits(&hdr_png, Some(FormatKind::Png), ok_limits)
        .expect("28_672 bytes covers native + to_rgba32f + RGBA16F output exactly");
}

#[test]
fn jpeg_webp_tiff_gif_and_jxl_extract_embedded_icc_profiles() {
    let p3 = p3_icc();

    let jpeg = encode_jpeg_with_icc(2, 2, &rgb_pixels(2, 2), &p3);
    let decoded = decode_bytes(&jpeg, Some(FormatKind::Jpeg)).expect("JPEG with ICC");
    assert!(decoded.as_rgba8().is_some());
    assert_eq!(decoded.color.primaries, ColorPrimaries::DisplayP3);
    assert_eq!(decoded.color.icc_description.as_deref(), Some("Display P3"));
    assert_eq!(decoded.color.icc_profile.as_deref(), Some(p3.as_slice()));

    let rgba = rgba_pixels(2, 2);
    let webp = encode_webp_with_icc(2, 2, &rgba, &p3);
    let decoded = decode_bytes(&webp, Some(FormatKind::Webp)).expect("WebP with ICC");
    assert!(decoded.as_rgba8().is_some());
    assert_eq!(decoded.color.primaries, ColorPrimaries::DisplayP3);
    assert_eq!(decoded.color.icc_description.as_deref(), Some("Display P3"));
    assert_eq!(decoded.color.icc_profile.as_deref(), Some(p3.as_slice()));

    let tiff = encode_tiff_with_icc(2, 2, &rgba, &p3);
    let decoded = decode_bytes(&tiff, Some(FormatKind::Tiff)).expect("TIFF with ICC");
    assert!(decoded.as_rgba8().is_some());
    assert_eq!(decoded.color.primaries, ColorPrimaries::DisplayP3);
    assert_eq!(decoded.color.icc_description.as_deref(), Some("Display P3"));
    assert_eq!(decoded.color.icc_profile.as_deref(), Some(p3.as_slice()));

    let base_gif = fixture_bytes("good/gif/palette_3x2.gif");
    let gif = gif_with_icc(&base_gif, &p3);
    let decoded =
        decode_bytes(&gif, Some(FormatKind::Gif)).expect("GIF with ICC application extension");
    assert!(decoded.as_rgba8().is_some());
    assert_eq!(decoded.color.primaries, ColorPrimaries::DisplayP3);
    assert_eq!(decoded.color.icc_description.as_deref(), Some("Display P3"));
    assert_eq!(decoded.color.icc_profile.as_deref(), Some(p3.as_slice()));

    // JXL exposes its rendered ICC profile through the decoder.
    let jxl = decode_bytes(
        &fixture_bytes("good/jxl/rgb6_3x2.jxl"),
        Some(FormatKind::Jxl),
    )
    .expect("SDR JXL");
    assert!(jxl.as_rgba8().is_some());
    assert_eq!(jxl.color.primaries, ColorPrimaries::Bt709);
    assert_eq!(jxl.color.transfer, TransferFunction::Srgb);
    assert!(!jxl.color.is_hdr);
    assert!(
        jxl.color.icc_profile.is_some(),
        "JXL rendered ICC must be extracted"
    );
    assert!(
        jxl.color
            .icc_description
            .as_deref()
            .is_some_and(|d| d.contains("Srgb"))
    );
}

#[test]
fn avif_colr_and_hdr10_high_bit_depth_decode_to_linear_rgba16f_with_exact_budget() {
    let p3 = p3_icc();
    let mut clli = Vec::new();
    clli.extend_from_slice(&1000u16.to_be_bytes());
    clli.extend_from_slice(&400u16.to_be_bytes());
    let mut mdcv = vec![0u8; 16];
    mdcv.extend_from_slice(&10_000_000u32.to_be_bytes());
    mdcv.extend_from_slice(&50u32.to_be_bytes());
    let mut nclx_payload = Vec::from(b"nclx".as_slice());
    nclx_payload.extend_from_slice(&9u16.to_be_bytes());
    nclx_payload.extend_from_slice(&16u16.to_be_bytes());
    nclx_payload.extend_from_slice(&9u16.to_be_bytes());
    nclx_payload.push(0);
    let mut colr_payload = Vec::from(b"rICC".as_slice());
    colr_payload.extend_from_slice(&p3);
    let ipco = be16_box(
        b"ipco",
        &[
            be16_box(b"colr", &colr_payload),
            be16_box(b"colr", &nclx_payload),
            be16_box(b"clli", &clli),
            be16_box(b"mdcv", &mdcv),
        ]
        .concat(),
    );
    let iprp = be16_box(b"iprp", &ipco);
    let mut meta_payload = vec![0u8; 4];
    meta_payload.extend_from_slice(&iprp);
    let synthetic = be16_box(b"meta", &meta_payload);
    let parsed = parse_avif_color_metadata(&synthetic);
    assert_eq!(parsed.icc_profile.as_deref(), Some(p3.as_slice()));
    let nclx = parsed.nclx.expect("nclx box parsed");
    assert_eq!((nclx.primaries, nclx.transfer, nclx.matrix), (9, 16, 9));
    assert!(!nclx.full_range);
    assert_eq!(
        parsed.hdr,
        HdrMetadata {
            max_cll: Some(1000),
            max_fall: Some(400),
            mastering_max_luminance: Some(1000),
            mastering_min_luminance: Some(50),
        }
    );

    // Append a valid colr/rICC box to a real AVIF container without shifting mdat extents;
    // decode extracts the ICC bytes and infers Display P3 for the 8-bit SDR image.
    let mut injected = fixture_bytes("good/avif/rgb6_3x2.avif");
    let mut colr = Vec::from(b"rICC".as_slice());
    colr.extend_from_slice(&p3);
    injected.extend_from_slice(&be16_box(b"colr", &colr));
    let decoded = decode_bytes(&injected, Some(FormatKind::Avif)).expect("AVIF with appended rICC");
    assert!(decoded.as_rgba8().is_some(), "8-bit SDR AVIF stays RGBA8");
    assert_eq!(decoded.color.primaries, ColorPrimaries::DisplayP3);
    assert_eq!(decoded.color.icc_description.as_deref(), Some("Display P3"));
    assert_eq!(decoded.color.icc_profile.as_deref(), Some(p3.as_slice()));

    // Real 10-bit BT.2020 + PQ AVIF fixture: colr nclx extraction and linear RGBA16F output.
    let hdr10 = fixture_bytes("good/avif/hdr10_bt2020_pq_32x24.avif");
    let metadata = parse_avif_color_metadata(&hdr10);
    let nclx = metadata.nclx.expect("10-bit AVIF carries colr/nclx");
    assert_eq!((nclx.primaries, nclx.transfer, nclx.matrix), (9, 16, 9));
    let decoded = decode_bytes(&hdr10, Some(FormatKind::Avif)).expect("10-bit HDR AVIF");
    assert_eq!((decoded.width, decoded.height), (32, 24));
    assert_eq!(decoded.format, FormatKind::Avif);
    assert_eq!(
        decoded.byte_len(),
        32 * 24 * 8,
        "10-bit AVIF Rgba16F is 8 B/px"
    );
    let words = decoded
        .as_rgba16f()
        .expect("10-bit AVIF must not be downgraded to RGBA8");
    assert_eq!(words.len(), 32 * 24 * 4);
    assert!(
        words.iter().any(|&word| word != 0),
        "decoded pixels are not all zero"
    );
    assert!(
        words.as_chunks::<4>().0.iter().all(|p| p[..3]
            .iter()
            .all(|&w| half_to_f32(w).is_finite() && half_to_f32(w) >= 0.0)),
        "PQ EOTF output must be finite non-negative linear light"
    );
    assert_eq!(decoded.color.primaries, ColorPrimaries::Bt2020);
    assert_eq!(decoded.color.transfer, TransferFunction::Linear);
    assert!(decoded.color.is_hdr);

    // Exact 8 B/px DecodeLimits boundary for 10-bit AVIF (32x24 = 768 pixels):
    // primary native YUV/decoder estimate 12 B/px + final RGBA16F 8 B/px = 15_360 bytes.
    let fail_limits = DecodeLimits {
        max_decode_alloc: 12_288,
        ..DecodeLimits::DEFAULT
    };
    let err = decode_bytes_with_limits(&hdr10, Some(FormatKind::Avif), fail_limits)
        .expect_err("old 4 B/px accounting (12_288) must now fail for Rgba16F");
    assert!(matches!(err, ImageError::TooLarge(_)), "got {err:?}");
    let ok_limits = DecodeLimits {
        max_decode_alloc: 15_360,
        ..DecodeLimits::DEFAULT
    };
    let short_limits = DecodeLimits {
        max_decode_alloc: 15_359,
        ..DecodeLimits::DEFAULT
    };
    assert!(
        matches!(
            decode_bytes_with_limits(&hdr10, Some(FormatKind::Avif), short_limits),
            Err(ImageError::TooLarge(_))
        ),
        "15_359 bytes is one byte below the AVIF worst-case admitted peak"
    );
    decode_bytes_with_limits(&hdr10, Some(FormatKind::Avif), ok_limits)
        .expect("15_360 bytes covers 12 B/px native + 8 B/px RGBA16F exactly");
}

#[test]
fn hdr_exr_float_jxl_and_16bit_jxl_preserve_linear_rgba16f() {
    let hdr = decode_bytes(
        &fixture_bytes("good/hdr/rgb6_3x2.hdr"),
        Some(FormatKind::Hdr),
    )
    .expect("HDR");
    assert_eq!(hdr.byte_len(), 3 * 2 * 8);
    let words = hdr.as_rgba16f().expect("Radiance HDR is Rgba16F");
    assert_eq!(words.len(), 3 * 2 * 4);
    assert!(
        half_to_f32(words[0]) > 0.9,
        "HDR red preserves linear radiance"
    );
    assert!(
        half_to_f32(words[5]) > 0.9,
        "HDR green preserves linear radiance"
    );
    assert!(
        half_to_f32(words[10]) > 0.9,
        "HDR blue preserves linear radiance"
    );
    assert_eq!(words[3], 0x3c00, "HDR alpha opaque");
    assert_eq!(hdr.color.primaries, ColorPrimaries::Bt709);
    assert_eq!(hdr.color.transfer, TransferFunction::Linear);
    assert!(hdr.color.is_hdr);
    // HDR peak = native RGB32F (72 B) + to_rgb32f conversion (12 B/px = 72 B) + RGBA16F (48 B).
    assert!(matches!(
        decode_bytes_with_limits(
            &fixture_bytes("good/hdr/rgb6_3x2.hdr"),
            Some(FormatKind::Hdr),
            DecodeLimits {
                max_decode_alloc: 191,
                ..DecodeLimits::DEFAULT
            },
        ),
        Err(ImageError::TooLarge(_))
    ));
    decode_bytes_with_limits(
        &fixture_bytes("good/hdr/rgb6_3x2.hdr"),
        Some(FormatKind::Hdr),
        DecodeLimits {
            max_decode_alloc: 192,
            ..DecodeLimits::DEFAULT
        },
    )
    .expect("192 bytes covers HDR native + to_rgb32f conversion + RGBA16F output exactly");

    let exr = decode_bytes(
        &fixture_bytes("good/exr/rgb6_3x2.exr"),
        Some(FormatKind::Exr),
    )
    .expect("EXR");
    assert_eq!(exr.byte_len(), 3 * 2 * 8);
    let words = exr.as_rgba16f().expect("OpenEXR is linear Rgba16F");
    assert_eq!(words.len(), 3 * 2 * 4);
    assert!(
        half_to_f32(words[0]) > 0.8,
        "EXR red preserves linear float values"
    );
    assert!(half_to_f32(words[3]) > 0.9, "EXR alpha preserved");
    assert_eq!(exr.color.primaries, ColorPrimaries::Bt709);
    assert_eq!(exr.color.transfer, TransferFunction::Linear);
    assert!(exr.color.is_hdr);
    // EXR peak = native RGB32F (72 B) + to_rgba32f conversion (16 B/px = 96 B) + RGBA16F (48 B).
    assert!(matches!(
        decode_bytes_with_limits(
            &fixture_bytes("good/exr/rgb6_3x2.exr"),
            Some(FormatKind::Exr),
            DecodeLimits {
                max_decode_alloc: 215,
                ..DecodeLimits::DEFAULT
            },
        ),
        Err(ImageError::TooLarge(_))
    ));
    decode_bytes_with_limits(
        &fixture_bytes("good/exr/rgb6_3x2.exr"),
        Some(FormatKind::Exr),
        DecodeLimits {
            max_decode_alloc: 216,
            ..DecodeLimits::DEFAULT
        },
    )
    .expect("216 bytes covers EXR native + to_rgba32f conversion + RGBA16F output exactly");

    let jxl_float = decode_bytes(
        &fixture_bytes("good/jxl/rgba_f32_modular_32x32.jxl"),
        Some(FormatKind::Jxl),
    )
    .expect("float JXL");
    assert_eq!(jxl_float.byte_len(), 32 * 32 * 8);
    let words = jxl_float.as_rgba16f().expect("float JXL must be Rgba16F");
    assert_eq!(words.len(), 32 * 32 * 4);
    assert!(half_to_f32(words[0]).is_finite());
    assert_eq!(jxl_float.color.transfer, TransferFunction::Linear);
    assert!(jxl_float.color.is_hdr);
    assert_eq!(jxl_float.color.primaries, ColorPrimaries::Bt709);
    assert!(
        jxl_float
            .color
            .icc_description
            .as_deref()
            .is_some_and(|d| d.contains("Linear"))
    );

    let jxl_16 = decode_bytes(
        &fixture_bytes("good/jxl/rgba16_modular_32x32.jxl"),
        Some(FormatKind::Jxl),
    )
    .expect("16-bit modular JXL");
    assert_eq!(jxl_16.byte_len(), 32 * 32 * 8);
    let words = jxl_16
        .as_rgba16f()
        .expect("16-bit modular JXL preserves high precision as Rgba16F");
    assert_eq!(words.len(), 32 * 32 * 4);
    assert_eq!(words[3], 0x3c00, "JXL alpha linear 1.0");
    assert_eq!(jxl_16.color.transfer, TransferFunction::Linear);
    assert_eq!(jxl_16.color.primaries, ColorPrimaries::Bt709);
    // SDR high-bit still renders through the CPU fallback at the original dimensions.
    assert_eq!(jxl_16.to_rgba8_sdr().len(), 32 * 32 * 4);

    // Float JXL memory precheck charges 8 B/px final output: 32x32 pixels at
    // 24 B/px Modular working + 12 B/px Rgba32F decoder extra + 8 B/px = 45_056 bytes.
    // The old RGBA8 final estimate (40_960) must now be rejected.
    let jxl_float_bytes = fixture_bytes("good/jxl/rgba_f32_modular_32x32.jxl");
    let old_rgba8_budget = DecodeLimits {
        max_decode_alloc: 40_960,
        ..DecodeLimits::DEFAULT
    };
    let err = decode_bytes_with_limits(&jxl_float_bytes, Some(FormatKind::Jxl), old_rgba8_budget)
        .expect_err("40_960 bytes omits the 8 B/px RGBA16F output charge");
    assert!(matches!(err, ImageError::TooLarge(_)), "got {err:?}");
    let exact_rgba16f_budget = DecodeLimits {
        max_decode_alloc: 45_056,
        ..DecodeLimits::DEFAULT
    };
    assert!(matches!(
        decode_bytes_with_limits(
            &jxl_float_bytes,
            Some(FormatKind::Jxl),
            DecodeLimits {
                max_decode_alloc: 45_055,
                ..DecodeLimits::DEFAULT
            },
        ),
        Err(ImageError::TooLarge(_))
    ));
    decode_bytes_with_limits(
        &jxl_float_bytes,
        Some(FormatKind::Jxl),
        exact_rgba16f_budget,
    )
    .expect("45_056 bytes covers JXL working + decoder + 8 B/px RGBA16F exactly");
}

#[test]
fn f16_conversion_and_sdr_fallback_roundtrip_hdr_samples() {
    assert_eq!(f32_to_f16(0.0), 0x0000);
    assert_eq!(f32_to_f16(1.0), 0x3c00);
    assert_eq!(f32_to_f16(0.5), 0x3800);
    assert!((half_to_f32(f32_to_f16(0.214_041_14)) - 0.214_041_14).abs() < 2e-4);

    // A wide-gamut Display P3 PNG decoded as RGBA8 can be color-managed in place.
    let p3 = p3_icc();
    let mut pixels = Vec::new();
    for _ in 0..4 {
        pixels.extend_from_slice(&[200, 120, 80, 255]);
    }
    let png = encode_png_with_icc(2, 2, &pixels, &p3);
    let decoded = decode_bytes(&png, Some(FormatKind::Png)).expect("P3 PNG");
    assert_eq!(
        rgba_at(&decoded, 0, 0),
        [200, 120, 80, 255],
        "raw RGBA8 preserves encoded P3 values"
    );
    let mut converted = decoded.as_rgba8().expect("P3 PNG is RGBA8").to_vec();
    let report = apply_color_management_rgba8(
        &mut converted,
        &decoded.color,
        ColorManagementMode::Srgb,
        None,
    );
    assert_eq!(report.outcome, ColorTransformOutcome::ConvertedSrgb);
    assert_eq!(&converted[..4], &[213, 115, 71, 255]);
}

struct IccCaptureLogger;
static ICC_LOGS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static ICC_LOGGER: std::sync::OnceLock<()> = std::sync::OnceLock::new();

impl log::Log for IccCaptureLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Warn
    }
    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata())
            && let Ok(mut logs) = ICC_LOGS.lock()
        {
            logs.push(record.args().to_string());
        }
    }
    fn flush(&self) {}
}

fn capture_icc_logs() {
    ICC_LOGGER.get_or_init(|| {
        let _ = log::set_boxed_logger(Box::new(IccCaptureLogger));
        log::set_max_level(log::LevelFilter::Warn);
    });
}

fn png_with_icc_bomb() -> Vec<u8> {
    let mut png = encode_png_rgba8(2, 2, &[255, 0, 0, 255].repeat(4));
    let inflated_bomb = vec![0u8; 8 * 1024 * 1024];
    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&inflated_bomb, 9);
    let mut iccp = b"bomb-profile\0\0".to_vec();
    iccp.extend_from_slice(&compressed);
    insert_png_chunk(&mut png, b"iCCP", &iccp);
    assert!(
        png.len() < 64 * 1024,
        "compressed bomb PNG must stay tiny: {}",
        png.len()
    );
    png
}

fn clear_icc_logs() {
    if let Ok(mut logs) = ICC_LOGS.lock() {
        logs.clear();
    }
}

fn icc_logs() -> Vec<String> {
    match ICC_LOGS.lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    }
}

fn assert_bomb_decoded_as_srgb(decoded: &rv_core::DecodedImage, label: &str) {
    assert_eq!(
        decoded.color,
        ColorInfo::srgb(),
        "{label}: oversized iCCP must fall back to sRGB"
    );
    let Some(pixels) = decoded.as_rgba8() else {
        panic!("{label}: SDR PNG stays RGBA8");
    };
    assert_eq!(&pixels[..4], &[255, 0, 0, 255], "{label}: pixels decode");
    let logs = icc_logs();
    assert!(
        logs.iter()
            .any(|line| line.contains("iCCP") && line.contains("4194304")),
        "{label}: expected capped iCCP warning, got {logs:?}"
    );
}

#[test]
fn oversized_bomb_png_iccp_is_bounded_and_falls_back_to_srgb_with_warning() {
    capture_icc_logs();
    clear_icc_logs();
    let png = png_with_icc_bomb();
    let started = std::time::Instant::now();
    let decoded =
        decode_bytes(&png, Some(FormatKind::Png)).expect("bounded iCCP rejection still decodes");
    let elapsed = started.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(2),
        "bounded work: {elapsed:?}"
    );
    assert_bomb_decoded_as_srgb(&decoded, "plain bomb");
}

#[test]
fn bomb_png_iccp_with_trailing_byte_and_truncated_tail_never_reverts_to_original() {
    capture_icc_logs();
    let tails: [(&str, Vec<u8>); 3] = [
        ("trailing byte", vec![0x5a]),
        (
            "truncated trailing chunk",
            vec![0, 0, 0, 0x20, b't', b'e', b'x', b't', 1, 2, 3],
        ),
        (
            "truncated second chunk header",
            vec![0, 0, 0, 0, b'I', b'D'],
        ),
    ];
    for (label, tail) in tails {
        clear_icc_logs();
        let mut png = png_with_icc_bomb();
        png.extend_from_slice(&tail);
        let started = std::time::Instant::now();
        let decoded = decode_bytes(&png, Some(FormatKind::Png)).unwrap_or_else(|error| {
            panic!("{label}: PNG with iCCP bomb + tail must still decode: {error}")
        });
        let elapsed = started.elapsed();
        assert!(
            elapsed < std::time::Duration::from_secs(2),
            "{label}: bounded work: {elapsed:?}"
        );
        assert_bomb_decoded_as_srgb(&decoded, label);
    }
}

#[test]
fn valid_png_iccp_with_trailing_malformed_tail_preserves_icc() {
    capture_icc_logs();
    clear_icc_logs();
    let p3 = p3_icc();
    let mut png = encode_png_with_icc(2, 2, &rgba_pixels(2, 2), &p3);
    png.extend_from_slice(&[0, 0, 0, 0x18, b'b', b'a', b'd', b't', 9, 9]);
    let decoded =
        decode_bytes(&png, Some(FormatKind::Png)).expect("trailing damage after valid iCCP");
    assert_eq!(decoded.color.primaries, ColorPrimaries::DisplayP3);
    assert_eq!(decoded.color.icc_description.as_deref(), Some("Display P3"));
    assert_eq!(decoded.color.icc_profile.as_deref(), Some(p3.as_slice()));
    assert!(icc_logs().iter().all(|line| !line.contains("iCCP")));
}

#[test]
fn recognized_srgb_icc_is_an_unchanged_fast_path() {
    use rv_image::color::{is_srgb_unchanged_color, parse_icc_profile};
    let srgb_icc = ColorProfile::new_srgb()
        .encode()
        .unwrap_or_else(|error| panic!("encode synthetic sRGB ICC: {error}"));
    let guarded = parse_icc_profile(&srgb_icc).expect("synthetic sRGB ICC parses");
    assert!(
        guarded.is_srgb(),
        "moxcms sRGB profile must be recognized structurally"
    );
    let info = color_info_from_icc_bytes(&srgb_icc);
    assert!(is_srgb_unchanged_color(&info));
    let original = vec![180u8, 120, 60, 255];
    let mut srgb_pixels = original.clone();
    let report =
        apply_color_management_rgba8(&mut srgb_pixels, &info, ColorManagementMode::Srgb, None);
    assert_eq!(report.outcome, ColorTransformOutcome::UnchangedSrgb);
    assert_eq!(
        srgb_pixels, original,
        "recognized sRGB ICC must not rewrite pixels"
    );

    let p3_icc = parse_icc_profile(&p3_icc()).expect("P3 ICC parses");
    let p3_info = color_info_from_icc_bytes(p3_icc.bytes());
    assert!(
        !p3_info
            .icc_profile
            .as_deref()
            .is_some_and(|_| is_srgb_unchanged_color(&p3_info))
    );

    let adobe = adobe_icc();
    let mut monitor_pixels = original.clone();
    let report = apply_color_management_rgba8(
        &mut monitor_pixels,
        &info,
        ColorManagementMode::Monitor,
        Some(&adobe),
    );
    assert_eq!(report.outcome, ColorTransformOutcome::ConvertedMonitor);
    assert_ne!(
        monitor_pixels, original,
        "sRGB source still transforms to a wide monitor"
    );
}
