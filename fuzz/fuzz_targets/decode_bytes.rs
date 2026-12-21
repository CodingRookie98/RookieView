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
        let expected = usize::try_from(
            u64::from(image.width)
                .saturating_mul(u64::from(image.height))
                .saturating_mul(4),
        )
        .ok();
        assert_eq!(Some(image.rgba8.len()), expected);
        assert_eq!(image.rgba8.len() % 4, 0);
    }
});
