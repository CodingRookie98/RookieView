// SPDX-License-Identifier: GPL-3.0-only
//! Fuzz target covering the full `decode_bytes` entry point across every declared format.

#![no_main]

use libfuzzer_sys::fuzz_target;
use rv_image::{FormatKind, decode_bytes};

const DECLARED_FORMATS: [Option<FormatKind>; 21] = [
    None,
    Some(FormatKind::Png),
    Some(FormatKind::Jpeg),
    Some(FormatKind::Bmp),
    Some(FormatKind::Webp),
    Some(FormatKind::Gif),
    Some(FormatKind::Tiff),
    Some(FormatKind::Ico),
    Some(FormatKind::Tga),
    Some(FormatKind::Qoi),
    Some(FormatKind::Pnm),
    Some(FormatKind::Hdr),
    Some(FormatKind::Exr),
    Some(FormatKind::Dds),
    Some(FormatKind::Jxl),
    Some(FormatKind::Psd),
    Some(FormatKind::Svg),
    Some(FormatKind::Jp2),
    Some(FormatKind::Pcx),
    Some(FormatKind::Avif),
    Some(FormatKind::Heif),
];

fuzz_target!(|data: &[u8]| {
    let Some((&selector, bytes)) = data.split_first() else {
        return;
    };
    let declared = DECLARED_FORMATS[usize::from(selector) % DECLARED_FORMATS.len()];
    if let Ok(image) = decode_bytes(bytes, declared) {
        let bytes_per_pixel = if image.as_rgba8().is_some() { 4u64 } else { 8u64 };
        let expected = usize::try_from(
            u64::from(image.width)
                .saturating_mul(u64::from(image.height))
                .saturating_mul(bytes_per_pixel),
        )
        .ok();
        assert_eq!(Some(image.byte_len()), expected);
        let expected_sdr = usize::try_from(
            u64::from(image.width)
                .saturating_mul(u64::from(image.height))
                .saturating_mul(4),
        )
        .ok();
        assert_eq!(Some(image.to_rgba8_sdr().len()), expected_sdr);
    }
});
