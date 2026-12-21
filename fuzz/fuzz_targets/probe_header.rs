// SPDX-License-Identifier: GPL-3.0-only
//! Fuzz target covering header-only dimension probes for every declared format.

#![no_main]

use libfuzzer_sys::fuzz_target;
use rv_image::FormatKind;
use rv_image::codecs::CodecRegistry;

const ALL_FORMATS: [FormatKind; 20] = [
    FormatKind::Png,
    FormatKind::Jpeg,
    FormatKind::Bmp,
    FormatKind::Webp,
    FormatKind::Gif,
    FormatKind::Tiff,
    FormatKind::Ico,
    FormatKind::Tga,
    FormatKind::Qoi,
    FormatKind::Pnm,
    FormatKind::Hdr,
    FormatKind::Exr,
    FormatKind::Dds,
    FormatKind::Jxl,
    FormatKind::Psd,
    FormatKind::Svg,
    FormatKind::Jp2,
    FormatKind::Pcx,
    FormatKind::Avif,
    FormatKind::Heif,
];

fuzz_target!(|data: &[u8]| {
    let registry = CodecRegistry::new();
    for format in ALL_FORMATS {
        if let Some((width, height)) = registry.probe_dimensions(data, format) {
            assert!(width > 0 && height > 0);
            assert!(width <= 16_384 && height <= 16_384);
            assert!(u64::from(width) * u64::from(height) <= 50_000_000);
        }
    }
});
